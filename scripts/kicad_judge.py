#!/usr/bin/env python3
"""Route corpus boards with Freerouting, and judge anyone's routed boards with KiCad's DRC.

  scripts/kicad_judge.py freeroute --out <dir> [--split core] [--jobs 6] [--limit 1200]
  scripts/kicad_judge.py judge --out <dir> [--split core] [--jobs 6]

`freeroute` takes the way a KiCad user would: KiCad's own Specctra export of
`unrouted.kicad_pcb`, Freerouting at its defaults (one thread), KiCad's import of the
session. Out of time (`--limit`), Freerouting stops itself and keeps what it has. It writes `<dir>/<board>.freerouting.kicad_pcb` and `<dir>/freerouting.json` (times).
`ecad-eval kicad <run> --out <dir>` writes eCad's beside them.

`judge` refills the pours and runs `kicad-cli pcb drc --severity-error` on every
`<board>.<router>.kicad_pcb` in <dir>, on the designer's board and on the unrouted one, each
with the board's own `.kicad_pro` and `.kicad_dru`. A violation the unrouted board has too
isn't the router's, and is left out. Clean: nothing unconnected and no violation of its own.
It writes `<dir>/judged.json` and prints a table. With `--joined`, a part's pads of one number
count as joined inside it, as eCad has them, for every router (`judged-joined.json`). See docs/evals.md.

ECAD_CORPUS is the corpus, KICAD the KiCad.app and FREEROUTING freerouting-cli.
"""
import argparse, concurrent.futures as cf, json, os, re, shutil, statistics, subprocess, sys, tempfile, time
from collections import Counter
from pathlib import Path

TOOLS = Path.home() / 'Code/router-tools'
KICAD = Path(os.environ.get('KICAD', TOOLS / 'kicad/KiCad.app')) / 'Contents'
CLI = KICAD / 'MacOS/kicad-cli'
PYTHON = KICAD / 'Frameworks/Python.framework/Versions/Current/bin/python3'
FREEROUTING = os.environ.get('FREEROUTING', str(TOOLS / 'freerouting/freerouting-cli'))
REPO = Path(__file__).resolve().parent.parent

EXPORT = '''import sys, pcbnew
sys.exit(not pcbnew.ExportSpecctraDSN(pcbnew.LoadBoard(sys.argv[1]), sys.argv[2]))'''
IMPORT = '''import sys, pcbnew
b = pcbnew.LoadBoard(sys.argv[1])
ok = pcbnew.ImportSpecctraSES(b, sys.argv[2])
pcbnew.SaveBoard(sys.argv[3], b)
sys.exit(not ok)'''
JOIN = '''import sys, pcbnew
b = pcbnew.LoadBoard(sys.argv[1])
for f in b.GetFootprints():
    f.SetDuplicatePadNumbersAreJumpers(True)
pcbnew.SaveBoard(sys.argv[1], b)'''
MEASURE = '''import sys, json, pcbnew
b = pcbnew.LoadBoard(sys.argv[1])
vias = [t for t in b.GetTracks() if t.Type() == pcbnew.PCB_VIA_T]
length = sum(t.GetLength() for t in b.GetTracks() if t.Type() != pcbnew.PCB_VIA_T) / 1e6
print("MEASURED" + json.dumps({"vias": len(vias), "length_mm": round(length, 3)}))'''

ROUTED = re.compile(r'\b(Track|Via|Zone|Arc)\b', re.I)
# What makes a board that doesn't work, whatever the fab: copper of two nets touching or too close.
HAIR = 0.005  # mm
SPACING = {'shorting_items', 'tracks_crossing', 'clearance'}


def kicad_python(code, *args):
    return subprocess.run([PYTHON, '-c', code, *map(str, args)], capture_output=True, text=True, timeout=600)


def beside(corpus, board, to):
    """The board's project and custom rules, where KiCad looks for them."""
    for ext in ('.kicad_pro', '.kicad_dru'):
        rules = corpus / 'boards' / board / f'board{ext}'
        if rules.exists():
            shutil.copy(rules, to.with_suffix(ext))


def freeroute(corpus, board, out, limit):
    row = {'status': 'ok'}
    with tempfile.TemporaryDirectory(prefix='freeroute-') as tmp:
        tmp = Path(tmp)
        pcb, dsn, ses = tmp / 'in.kicad_pcb', tmp / 'in.dsn', tmp / 'in.ses'
        shutil.copy(corpus / 'boards' / board / 'unrouted.kicad_pcb', pcb)
        beside(corpus, board, pcb)
        made = kicad_python(EXPORT, pcb, dsn)
        if not dsn.exists():
            return {'status': 'export failed', 'error': made.stderr[-400:]}
        started = time.time()
        with open(out / f'{board}.freerouting.log', 'w') as log:
            try:
                subprocess.run([FREEROUTING, '-de', dsn, '-do', ses, '-mt', '1',
                                f'--router.job_timeout={time.strftime("%H:%M:%S", time.gmtime(limit))}'], stdin=subprocess.DEVNULL,
                               stdout=log, stderr=log, timeout=limit + 300, cwd=tmp)
            except subprocess.TimeoutExpired:
                row['status'] = 'out of time'
        row['seconds'] = round(time.time() - started, 2)
        if not ses.exists():
            return {**row, 'status': row['status'] if row['status'] != 'ok' else 'no output'}
        made = kicad_python(IMPORT, pcb, ses, out / f'{board}.freerouting.kicad_pcb')
        if made.returncode:
            return {**row, 'status': 'import failed', 'error': made.stderr[-400:]}
    return row


def kind(violation):
    """A violation's rule, with a ~ when it's short of it by less than HAIR."""
    gap = re.search(r'([\d.]+) mm; actual (-?[\d.]+) mm', violation['description'])
    near = gap and 0 <= float(gap[1]) - float(gap[2]) < HAIR
    return violation['type'] + ('~' if near else '')


def drc(corpus, board, source, joined):
    """KiCad's errors on `source`: violations by what and where, and how many unconnected."""
    with tempfile.TemporaryDirectory(prefix='judge-') as tmp:
        pcb, report = Path(tmp) / 'board.kicad_pcb', Path(tmp) / 'drc.json'
        shutil.copy(source, pcb)
        beside(corpus, board, pcb)
        if joined:
            made = kicad_python(JOIN, pcb)
            if made.returncode:
                raise RuntimeError(made.stderr[-300:])
        ran = subprocess.run([CLI, 'pcb', 'drc', '--format', 'json', '--severity-error', '--refill-zones',
                              '-o', report, pcb], capture_output=True, text=True, timeout=1200)
        if not report.exists():
            raise RuntimeError(f'{source}: {ran.stdout[-300:]} {ran.stderr[-300:]}')
        d = json.loads(report.read_text())
        measured = next(l for l in kicad_python(MEASURE, pcb).stdout.splitlines() if l.startswith('MEASURED'))
    # A fault between pads alone isn't a router's, and KiCad doesn't name the same ones each time.
    found = Counter((kind(v), tuple(sorted(i['uuid'] for i in v['items']))) for v in d['violations']
                    if any(ROUTED.search(i['description']) for i in v['items']))
    return found, len(d['unconnected_items']), json.loads(measured[len('MEASURED'):])


def judge(corpus, board, sources, joined):
    start, wanted, _ = drc(corpus, board, corpus / 'boards' / board / 'unrouted.kicad_pcb', joined)
    rows = {}
    for router, source in sources.items():
        try:
            found, unconnected, measured = drc(corpus, board, source, joined)
        except Exception as e:
            rows[router] = {'status': f'{type(e).__name__}: {e}'}
            continue
        own = Counter(rule for (rule, _), n in (found - start).items() for _ in range(n))
        rows[router] = {'status': 'ok', 'wanted': wanted, 'open': unconnected, 'violations': dict(own),
                        'all_violations': sum(found.values()), 'clean': not own and unconnected == 0, **measured}
    return rows


def pool(jobs, boards, work):
    done = {}
    with cf.ThreadPoolExecutor(jobs) as threads:
        asked = {threads.submit(work, b): b for b in boards}
        for f in cf.as_completed(asked):
            done[asked[f]] = f.result()
            print(f'[{len(done)}/{len(boards)}] {asked[f]} {json.dumps(done[asked[f]])[:300]}', file=sys.stderr, flush=True)
    return dict(sorted(done.items()))


def table(judged):
    print(f'{"router":14} {"clean":>5} {"whole":>5} {"spaced":>6} {"failed":>6} {"open":>6} {"wanted":>6}   boards breaking each rule (times)')
    for router in sorted({r for rows in judged.values() for r in rows}):
        rows = [rows.get(router, {'status': 'missing'}) for rows in judged.values()]
        ok = [r for r in rows if r['status'] == 'ok']
        boards, times = Counter(k for r in ok for k in r['violations']), sum((Counter(r['violations']) for r in ok), Counter())
        spaced = sum(r['open'] == 0 and not SPACING & set(r['violations']) for r in ok)
        print(f'{router:14} {sum(r["clean"] for r in ok):5} {sum(r["open"] == 0 for r in ok):5} {spaced:6} {len(rows) - len(ok):6} '
              f'{sum(r["open"] for r in ok):6} {sum(r["wanted"] for r in ok):6}   '
              + ', '.join(f'{k} {n} ({times[k]})' for k, n in boards.most_common()))
    print('clean: nothing open, no rule broken. whole: nothing open. spaced: whole, with no short or clearance fault. ~: by under 5 µm.')


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('command', choices=['freeroute', 'judge'])
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--split', default='core')
    p.add_argument('--boards', help='only boards whose names hold one of these, by commas')
    p.add_argument('--jobs', type=int, default=6)
    p.add_argument('--limit', type=float, default=1200, help='seconds Freerouting has for a board')
    p.add_argument('--joined', action='store_true', help="judge with a part's pads of one number joined inside it")
    a = p.parse_args()
    corpus = Path(os.environ['ECAD_CORPUS']).expanduser()
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    boards = json.loads((REPO / 'crates/ecad-eval/splits.json').read_text())[a.split]
    if a.boards:
        boards = [b for b in boards if any(part in b for part in a.boards.split(','))]
    if a.command == 'freeroute':
        rows = pool(a.jobs, boards, lambda b: freeroute(corpus, b, out, a.limit))
        kept = out / 'freerouting.json'
        rows = {**(json.loads(kept.read_text()) if kept.exists() else {}), **rows}
        kept.write_text(json.dumps(rows, indent=1) + '\n')
        times = [r['seconds'] for r in rows.values() if 'seconds' in r]
        print(Counter(r['status'] for r in rows.values()), 'median', statistics.median(times), 's, most', max(times), 's')
        return
    routers = sorted({f.name.split('.')[-2] for f in out.glob('*.kicad_pcb')})

    def work(board):
        sources = {'designer': corpus / 'boards' / board / 'board.kicad_pcb'}
        sources |= {r: f for r in routers if (f := out / f'{board}.{r}.kicad_pcb').exists()}
        return judge(corpus, board, sources, a.joined)

    judged = pool(a.jobs, boards, work)
    (out / ('judged-joined.json' if a.joined else 'judged.json')).write_text(json.dumps(judged, indent=1) + '\n')
    table(judged)


if __name__ == '__main__':
    main()
