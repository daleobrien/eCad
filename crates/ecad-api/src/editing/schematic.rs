//! The edits of the schematic: parts' fields, nets' and classes'
//! properties, numbering, and Design Check's fixes (one of which widens a
//! track on the board).

use ecad_core::annotate::{self, AnnotateMode, Renaming};
use ecad_core::checks::Fix;
use ecad_core::net_props::{parse_amount, ClassPick, ClassValue, NetProps, Priority};
use ecad_core::part_edit::InspectorField;
use ecad_core::rules::guessed_base;
use ecad_core::units::members;
use ecad_core::{Drawing, Netlist, PartInfo};
use uuid::Uuid;

use super::names::parts_named;
use super::{Done, On};
use crate::edit_args::*;
use crate::error::{ApiError, ApiResult};
use crate::reply::{Annotated, Edited, Renamed};
use crate::session::Session;
use crate::Api;

impl Api {
    pub(crate) fn set_field(&mut self, args: &SetFieldArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let value = args.value.trim();
        let (mut edited, _) = self.edit(on, |drawing| {
            let groups = parts_named(drawing, &args.parts)?;
            let mut done = Done::new(());
            let changed = match (args.field, args.own_field.as_deref().map(str::trim)) {
                (Some(PartField::Reference), None) => {
                    done.notes = check_reference(drawing, &groups, value)?;
                    set_info(drawing, groups, InspectorField::Reference, value)
                }
                (Some(PartField::Footprint), None) => set_footprints(drawing, &groups, value),
                (Some(field), None) => set_info(drawing, groups, inspector(field), value),
                (None, Some("")) => {
                    return Err(ApiError::bad_argument("`own_field` is empty: name it"))
                }
                (None, Some(name)) => set_own(drawing, &groups, name, value),
                _ => {
                    return Err(ApiError::bad_argument(
                        "give one of `field` and `own_field`",
                    ))
                }
            };
            Ok(changed.then_some(done))
        })?;
        if args.field == Some(PartField::Footprint) && !value.is_empty() {
            let session = self.session(&args.session)?;
            edited.notes.extend(missing_footprint(session, value));
        }
        Ok(edited)
    }

    pub(crate) fn set_net_property(&mut self, args: &SetNetPropertyArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let value = match (&args.value, args.clear) {
            (Some(value), false) => Some(value),
            (None, true) => None,
            _ => return Err(ApiError::bad_argument("give one of `value` and `clear`")),
        };
        let (edited, _) = self.edit(on, |drawing| {
            let changed = match (&args.net, &args.class) {
                (Some(net), None) => set_on_net(drawing, net, args.property, value)?,
                (None, Some(class)) => set_on_class(drawing, class, args.property, value)?,
                _ => return Err(ApiError::bad_argument("give one of `net` and `class`")),
            };
            Ok(changed.then(|| Done::new(())))
        })?;
        Ok(edited)
    }

    pub(crate) fn annotate(&mut self, args: &AnnotateArgs) -> ApiResult<Annotated> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let mode = match args.mode {
            Numbering::FillGaps => AnnotateMode::FillGaps,
            Numbering::Renumber => AnnotateMode::Renumber,
        };
        let (edit, plan) = self.edit(on, |drawing| Ok(number(drawing, mode).map(Done::new)))?;
        let renamed = |r: Renaming| Renamed {
            part: r.part.to_string(),
            from: r.from,
            to: r.to,
        };
        Ok(Annotated {
            edit,
            renamed: plan.into_iter().flatten().map(renamed).collect(),
        })
    }

    pub(crate) fn apply_fix(&mut self, args: &ApplyFixArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let fix = find_fix(self.editable(&on)?, &args.fix_key)?;
        let change = |drawing: &mut Drawing| {
            let mut done = Done::new(());
            let changed = match &fix {
                Fix::Annotate => {
                    let plan = number(drawing, AnnotateMode::FillGaps).unwrap_or_default();
                    let told = |r: &Renaming| format!("{} is now {}", r.from, r.to);
                    done.notes = plan.iter().map(told).collect();
                    !plan.is_empty()
                }
                fix => fix.apply(drawing),
            };
            Ok(changed.then_some(done))
        };
        let (edited, _) = match &fix {
            Fix::Route { .. } => {
                return Err(ApiError::bad_argument(
                    "that fix is to route it: use `route`, then `lay`",
                ))
            }
            Fix::WidenTrack { .. } => self.edit_board(on, |_, drawing| change(drawing))?,
            _ => self.edit(on, change)?,
        };
        Ok(edited)
    }
}

/// Number `drawing`'s parts in `mode`: what it renamed, if anything.
fn number(drawing: &mut Drawing, mode: AnnotateMode) -> Option<Vec<Renaming>> {
    let plan = annotate::plan(drawing, mode);
    if plan.is_empty() {
        return None;
    }
    annotate::apply(drawing, &plan);
    Some(plan)
}

/// The fix with `key`, if the drawing's problem still has it.
fn find_fix(session: &mut Session, key: &str) -> ApiResult<Fix> {
    let (problem, _) = key
        .rsplit_once('#')
        .ok_or_else(|| ApiError::bad_argument("`fix_key` isn't a fix's key: `check` gives them"))?;
    let report = session.report();
    let waived = report.waived.iter().map(|(issue, _)| issue);
    let issues: Vec<_> = report.open.iter().chain(waived).collect();
    let fix = issues
        .iter()
        .find(|issue| issue.fix_key().as_deref() == Some(key))
        .and_then(|issue| issue.fix.clone());
    if let Some(fix) = fix {
        return Ok(fix);
    }
    if issues.iter().any(|issue| issue.key == problem) {
        return Err(ApiError::conflict(format!(
            "the fix for {problem} is another one now: `check` again"
        )));
    }
    Err(ApiError::not_found(format!("no problem {problem} now")))
}

fn inspector(field: PartField) -> InspectorField {
    match field {
        PartField::Reference => InspectorField::Reference,
        PartField::Prefix => InspectorField::Prefix,
        PartField::Name => InspectorField::Name,
        PartField::Value => InspectorField::Value,
        PartField::Footprint => InspectorField::Footprint,
        PartField::Manufacturer => InspectorField::Manufacturer,
        PartField::Description => InspectorField::Description,
        PartField::Datasheet => InspectorField::Datasheet,
    }
}

fn set_info(drawing: &mut Drawing, groups: Vec<Uuid>, field: InspectorField, value: &str) -> bool {
    drawing.set_info_field(&groups.into_iter().collect(), field, value)
}

/// Refuse a reference for several parts, or one that can't be read; note
/// the parts that have it already.
fn check_reference(drawing: &Drawing, groups: &[Uuid], value: &str) -> ApiResult<Vec<String>> {
    let &[group] = groups else {
        return Err(ApiError::bad_argument("`reference` takes one part"));
    };
    let Some((prefix, index)) = PartInfo::parse_reference(value) else {
        return Err(ApiError::bad_argument(format!(
            "{value:?} isn't a reference: give one like \"R12\", or \"R?\" for no number"
        )));
    };
    let mut same = drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .filter(|part| ecad_core::units::group_id(part) != group)
        .filter_map(|part| part.info.as_ref())
        .filter(|info| info.prefix == prefix && info.index == index && index.is_some());
    let taken = same.next().is_some();
    Ok(taken
        .then(|| format!("another part is {value} too"))
        .into_iter()
        .collect())
}

/// Give `groups` footprint `name`, on the schematic and the board.
fn set_footprints(drawing: &mut Drawing, groups: &[Uuid], name: &str) -> bool {
    let mut changed = false;
    for &group in groups {
        let part = members(drawing, group).first().map(|part| part.id);
        changed |= part.is_some_and(|part| drawing.set_footprint(part, name));
    }
    changed
}

/// A note when footprint `name` was looked up and not found.
fn missing_footprint(session: &Session, name: &str) -> Option<String> {
    let found = session.footprints.get(name).is_some_and(|f| f.is_some());
    (!found).then(|| format!("neither the drawing nor the parts library has footprint {name}"))
}

fn set_own(drawing: &mut Drawing, groups: &[Uuid], name: &str, value: &str) -> bool {
    let mut changed = false;
    for &group in groups {
        changed |= drawing.change_info(group, |info| info.set_field(name, value));
    }
    changed
}

/// `value` as a number in `unit`: "a", "v" or "mm".
fn amount(value: &PropertyValue, unit: &str) -> ApiResult<f64> {
    let read = match value {
        PropertyValue::Number(number) => Some(*number),
        PropertyValue::Text(text) => parse_amount(text, unit).flatten(),
    };
    read.filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(|| {
        let what = match unit {
            "a" => "a current in amps, like 0.5 or \"500 mA\"",
            "v" => "a voltage, like 3.3 or \"3.3 V\"",
            _ => "a length in millimetres, like 0.25",
        };
        ApiError::bad_argument(format!("`value` must be {what}"))
    })
}

fn text(value: &PropertyValue) -> ApiResult<&str> {
    match value {
        PropertyValue::Text(text) => Ok(text.trim()),
        PropertyValue::Number(_) => Err(ApiError::bad_argument("`value` must be text")),
    }
}

/// Set `property` of net `name` to `value`, or unset it.
fn set_on_net(
    drawing: &mut Drawing,
    name: &str,
    property: NetProperty,
    value: Option<&PropertyValue>,
) -> ApiResult<bool> {
    let netlist = Netlist::new(drawing);
    let net = netlist
        .nets
        .iter()
        .find(|net| net.name == name)
        .ok_or_else(|| ApiError::not_found(format!("no net {name}")))?;
    if !net.is_named {
        return Err(ApiError::bad_argument(format!(
            "{name} is a made-up name that can change: give the net a label first"
        )));
    }
    let mut props: NetProps = drawing.net_props(name);
    let number = |unit| value.map(|value| amount(value, unit)).transpose();
    match property {
        NetProperty::Class => {
            props.class = match value {
                Some(value) => {
                    let pick = class_named(drawing, text(value)?)?;
                    drawing.stored_class(pick, guessed_base(drawing, net))
                }
                None => None,
            }
        }
        NetProperty::Priority => {
            props.priority = match value {
                Some(value) => priority(text(value)?)?,
                None => Priority::default(),
            }
        }
        NetProperty::PairWith => {
            props.pair_with = match value {
                Some(value) => Some(partner(&netlist, name, text(value)?)?),
                None => None,
            }
        }
        NetProperty::Current => props.current = number("a")?,
        NetProperty::Voltage => props.voltage = number("v")?,
        NetProperty::PairGap => props.pair_gap = number("mm")?,
        NetProperty::MaxLength => props.length = number("mm")?,
        NetProperty::MinLength => props.min_length = number("mm")?,
        NetProperty::TrackWidth => props.track_width = number("mm")?,
        NetProperty::Clearance => props.clearance = number("mm")?,
        NetProperty::NarrowEnds => props.narrow_ends = value.map(yes_or_no).transpose()?,
    }
    Ok(drawing.set_net_props(name, props))
}

/// Set `property` of class `name` to `value`, or unset it.
fn set_on_class(
    drawing: &mut Drawing,
    name: &str,
    property: NetProperty,
    value: Option<&PropertyValue>,
) -> ApiResult<bool> {
    let pick = class_named(drawing, name)?;
    let which = match property {
        NetProperty::TrackWidth => ClassValue::TrackWidth,
        NetProperty::Clearance => ClassValue::Clearance,
        NetProperty::NarrowEnds => {
            let to = value.map(yes_or_no).transpose()?;
            return Ok(drawing.set_class_narrow_ends(pick, to));
        }
        _ => {
            return Err(ApiError::bad_argument(
                "a class has only `track_width`, `clearance` and `narrow_ends`",
            ))
        }
    };
    let to = value.map(|value| amount(value, "mm")).transpose()?;
    Ok(drawing.set_class_value(pick, which, to))
}

fn class_named(drawing: &Drawing, name: &str) -> ApiResult<ClassPick> {
    drawing
        .class_pick(name)
        .ok_or_else(|| ApiError::not_found(format!("no net class {name}")))
}

fn yes_or_no(value: &PropertyValue) -> ApiResult<bool> {
    match text(value)?.to_ascii_lowercase().as_str() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(ApiError::bad_argument("give \"yes\" or \"no\"")),
    }
}

fn priority(name: &str) -> ApiResult<Priority> {
    Priority::ALL
        .into_iter()
        .find(|priority| priority.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| ApiError::bad_argument("a priority is \"low\", \"normal\" or \"first\""))
}

/// The net `other` for net `name` to pair with.
fn partner(netlist: &Netlist, name: &str, other: &str) -> ApiResult<String> {
    if other == name {
        return Err(ApiError::bad_argument("a net can't pair with itself"));
    }
    let net = netlist.nets.iter().find(|net| net.name == other);
    match net {
        Some(net) if net.is_named => Ok(net.name.clone()),
        Some(_) => Err(ApiError::bad_argument(format!(
            "{other} is a made-up name that can change: give the net a label first"
        ))),
        None => Err(ApiError::not_found(format!("no net {other}"))),
    }
}
