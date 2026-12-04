# Pin table examples

Test cases for **Tools ▸ New Part from Pin Table** (see the *Pin tables*
item in [using.md](using.md)). Copy a table, choose the menu item, and check
what the Details panel lists.

## 1. CSV with headings (a 555 timer)

```
Pin,Name,Type
1,GND,Power
2,TRIG,Input
3,OUT,Output
4,RESET,Input
5,CTRL,Input
6,THR,Input
7,DIS,Open Drain
8,VCC,Power
```

Expect 8 pins, all typed from the table: power and inputs down the left,
OUT and DIS (open collector) down the right.

## 2. A datasheet paste: spaces, no headings, missing types and junk

```
Pin Description
1 VDD
2 SDA I/O
3 SCL Input
4 ADDR in
5 INT open drain
6 NC
7 GND Power In
8 VSS
Note: exposed pad must be connected to ground
```

Expect 8 pins, and 2 lines not read (1, "Pin Description", which names no
column so isn't taken as headings, and 9, the note):

- **Guessed** from the name, shown lighter: VDD power, NC not connected, VSS
  ground.
- **From the table:** SDA I/O, ADDR input, INT open collector, GND power
  ("Power In").
- Power, inputs and the like down the left; SDA and INT down the right.

## Round trip

1. Place table 1.
2. In the new part's open **Pins** list, click **Copy Table**.
3. Paste it into a spreadsheet or text editor; rename pin 2 to `TRIGGER` and
   change pin 7's type to `I/O`.
4. Copy the table and click **Paste Table**: pin 2 is renamed and pin 7
   retyped, and one ⌘Z undoes both.
