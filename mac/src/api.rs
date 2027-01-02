//! What the Swift side asks for by name: a method and its arguments as
//! JSON in, an answer as JSON out. Everything here is quick; rendering and
//! exporting have calls of their own (`lib.rs`).

use crate::controls;
use crate::screens::{self, Screen};
use crate::service::{Cmd, Handle};
use gloaming_core::cycle;
use gloaming_scenes::config::{self, RandomChoices, Scene, Time};
use gloaming_scenes::generators;
use gloaming_scenes::presets::{Preset, Store};
use gloaming_scenes::saving::{self, Answer, Origin};
use gloaming_scenes::size;
use gloaming_scenes::state::State;
use gloaming_scenes::thumbs;
use serde::Deserialize;
use serde_json::{Value, json};

type Answered = Result<Value, String>;

fn arg<T: for<'de> Deserialize<'de>>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args[name].clone()).map_err(|e| format!("{name}: {e}"))
}

fn scene(args: &Value) -> Result<Scene, String> {
    Ok(Scene {
        generator: arg(args, "generator")?,
        settings: args["settings"].clone(),
        seed: arg(args, "seed")?,
    })
}

fn kind(id: &str) -> Result<&'static generators::Kind, String> {
    generators::kind(id).ok_or_else(|| format!("no generator called {id}"))
}

fn origin(value: &Value) -> Origin {
    let name = value["name"].as_str().unwrap_or_default().to_owned();
    match value["kind"].as_str() {
        Some("own") => Origin::Own(name),
        Some("copy") => Origin::Copy(name),
        _ => Origin::New,
    }
}

/// The generators, with what a random pick chooses between.
fn kinds() -> Value {
    generators::kinds()
        .iter()
        .map(|kind| {
            let options: Vec<Value> = (kind.options)()
                .iter()
                .map(|list| {
                    let names: Vec<Value> = list
                        .names
                        .iter()
                        .map(|n| json!({ "value": n, "title": list.title_of(n) }))
                        .collect();
                    json!({ "key": list.key, "title": list.title, "names": names })
                })
                .collect();
            json!({
                "id": kind.id,
                "title": kind.title,
                "timed": kind.at_hour.is_some(),
                "options": options,
            })
        })
        .collect()
}

/// Every tile of the gallery but Surprise Me, in order.
fn gallery() -> Value {
    config::presets()
        .into_iter()
        .map(|tile| {
            let title = generators::kind(&tile.scene.generator).map_or("", |k| k.title);
            json!({
                "key": tile.key,
                "name": tile.name,
                "own": tile.own,
                "generator": tile.scene.generator,
                "title": title,
                "label": tile.scene.label(),
                "settings": tile.scene.settings,
                "seed": tile.scene.seed,
                // The picture that came with the application, for a
                // built-in one: shown as it is, never rendered.
                "thumbnail": thumbs::bundled(&tile.scene),
            })
        })
        .collect()
}

/// What the editor needs to know about the scene in it.
fn describe(args: &Value) -> Answered {
    let scene = scene(args)?;
    let kind = kind(&scene.generator)?;
    let settings = controls::normalized(kind.id, &scene.settings);
    let timed = kind.has_time_of_day(&settings, scene.seed);
    Ok(json!({
        "settings": settings,
        "groups": controls::groups(kind.id, &settings),
        "label": (kind.label)(&settings, scene.seed),
        "file_stem": (kind.file_stem)(&settings, scene.seed),
        "title": kind.title,
        "cycles": timed && kind.cycle_scene.is_some(),
    }))
}

/// The sizes a picture can be exported at, for these screens.
fn sizes(args: &Value) -> Answered {
    let screens: Vec<Screen> = arg(args, "screens")?;
    let measured = screens::measure(&screens);
    let list: Vec<Value> = size::choices(measured.as_ref())
        .iter()
        .map(|choice| {
            let (width, height) = match choice {
                size::Choice::Screens => measured
                    .as_ref()
                    .map_or((7680, 2160), |s| (s.width, s.height)),
                size::Choice::Screen(w, h) | size::Choice::Fixed(w, h, _) => (*w, *h),
                size::Choice::Custom => (0, 0),
            };
            json!({
                "name": choice.name(),
                "label": choice.label(measured.as_ref()),
                "width": width,
                "height": height,
                "custom": *choice == size::Choice::Custom,
            })
        })
        .collect();
    Ok(json!({ "choices": list, "min": size::MIN, "max": size::MAX }))
}

/// What a day cycle of this scene would be: its sun times and how many
/// frames it has.
fn cycle_info(args: &Value) -> Answered {
    let scene = scene(args)?;
    let kind = kind(&scene.generator)?;
    let dense: u32 = arg(args, "dense")?;
    let make = kind.cycle_scene.ok_or("this generator has no day cycle")?;
    let daylight = make(&scene.settings, 64, 64, scene.seed).daylight();
    let (rise, set) = daylight.unwrap_or(cycle::DEFAULT_DAYLIGHT);
    let clock = |hours: f64| cycle::clock((hours * 60.0).round() as u32);
    Ok(json!({
        "sunrise": clock(rise),
        "sunset": clock(set),
        "frames": cycle::frame_times(daylight, dense).len(),
    }))
}

/// Save a scene as one of the user's presets, replacing one of that name.
fn preset_save(args: &Value) -> Answered {
    let scene = scene(args)?;
    let name: String = arg(args, "name")?;
    let preset = Preset {
        name: name.clone(),
        seed: scene.seed,
        settings: controls::normalized(&scene.generator, &scene.settings),
    };
    Store::load()
        .add(&scene.generator, preset)
        .map_err(|e| format!("Could not save the presets: {e}"))?;
    Ok(json!({ "key": config::preset_key(&scene.generator, true, &name), "name": name }))
}

/// "Duplicate" on a tile: one of your own with the same scene, under the
/// next free name.
fn duplicate(args: &Value) -> Answered {
    let key: String = arg(args, "key")?;
    let tile = config::presets()
        .into_iter()
        .find(|p| p.key == key)
        .ok_or("that wallpaper is no longer there")?;
    let generator = tile.scene.generator.clone();
    let mut store = Store::load();
    let name = saving::duplicate_name(
        &store.names(&generator),
        &tile.name,
        tile.own,
        &tile.scene.label(),
    );
    let preset = Preset {
        name: name.clone(),
        seed: tile.scene.seed,
        settings: tile.scene.settings,
    };
    store
        .add(&generator, preset)
        .map_err(|e| format!("Could not save the presets: {e}"))?;
    Ok(json!({ "key": config::preset_key(&generator, true, &name), "name": name }))
}

/// What "Use as Wallpaper" and "Save to Gallery" do first, and the texts
/// of the questions they may ask.
fn save_plan(args: &Value) -> Answered {
    let origin = origin(&args["origin"]);
    let scene = scene(args)?;
    let dirty: bool = arg(args, "dirty")?;
    let store = Store::load();
    let label = scene.label();
    let plan = match saving::plan(&origin, dirty) {
        saving::Plan::Keep(name) => json!({
            "plan": "keep",
            "key": config::preset_key(&scene.generator, true, &name),
        }),
        saving::Plan::SaveNew => json!({ "plan": "save_new" }),
        saving::Plan::Ask(name) => json!({
            "plan": "ask", "name": name, "body": saving::save_changes_body(&name),
        }),
    };
    Ok(json!({
        "plan": plan,
        // The name a new wallpaper gets without asking.
        "new_name": store.free_name(&scene.generator, &label),
        "discard_body": saving::discard_body(&origin),
    }))
}

/// The name your own wallpaper is saved under for the answer to "Save
/// Changes?".
fn save_target(args: &Value) -> Answered {
    let scene = scene(args)?;
    let name: String = arg(args, "name")?;
    let old_label: String = arg(args, "old_label")?;
    let answer = match args["answer"].as_str() {
        Some("replace") => Answer::Replace,
        _ => Answer::SaveAsNew,
    };
    let store = Store::load();
    Ok(json!(saving::target(
        answer,
        &store.names(&scene.generator),
        &name,
        &old_label,
        &scene.label(),
    )))
}

/// How a thumbnail of the wallpaper is made for the gallery.
fn thumb_plan(args: &Value) -> Answered {
    let width: u32 = arg(args, "width")?;
    let height: u32 = arg(args, "height")?;
    let crop: (f64, f64) = arg(args, "crop")?;
    let scale: u32 = arg(args, "scale")?;
    Ok(json!({ "draft": screens::draft_width(width, height, crop, scale) }))
}

fn service(service: Option<&Handle>, args: &Value) -> Answered {
    let service = service.ok_or("the background service is not running")?;
    let key = || arg::<String>(args, "key");
    let cmd = match args["cmd"].as_str().unwrap_or_default() {
        "show" => Cmd::Show(key()?),
        "toggle" => Cmd::Toggle(key()?),
        "next" => Cmd::Next,
        "stop" => Cmd::Stop,
        "resume" => Cmd::Resume,
        "set_time" => Cmd::SetTime(match args["time"].as_str() {
            Some("live") => Time::Live,
            Some("cycle") => Time::Cycle,
            _ => Time::Fixed,
        }),
        "set_daily" => Cmd::SetDaily(arg(args, "daily")?),
        "set_random" => Cmd::SetRandom(arg::<RandomChoices>(args, "random")?),
        "preset_changed" => Cmd::PresetChanged(key()?),
        "delete_preset" => Cmd::DeletePreset(key()?),
        "stop_build" => Cmd::StopBuild,
        "screens" => Cmd::Screens(arg(args, "screens")?),
        "power_saver" => Cmd::PowerSaver(arg(args, "on")?),
        "foreign" => Cmd::Foreign,
        other => return Err(format!("no service command called {other:?}")),
    };
    service.send(cmd);
    Ok(Value::Null)
}

/// Answer one call.
///
/// # Errors
///
/// A sentence for the user when the method is unknown, its arguments are
/// wrong, or what it does fails (reading or writing a preset, for one).
pub fn call(handle: Option<&Handle>, method: &str, args: &Value) -> Answered {
    match method {
        "kinds" => Ok(kinds()),
        "gallery" => Ok(gallery()),
        "describe" => describe(args),
        "sizes" => sizes(args),
        "cycle_info" => cycle_info(args),
        "preset_save" => preset_save(args),
        "duplicate" => duplicate(args),
        "save_plan" => save_plan(args),
        "save_target" => save_target(args),
        "thumb_plan" => thumb_plan(args),
        "parts" => {
            let screens: Vec<Screen> = arg(args, "screens")?;
            let parts = screens::parts(&screens, arg(args, "width")?, arg(args, "height")?);
            serde_json::to_value(parts).map_err(|e| e.to_string())
        }
        "state_load" => {
            serde_json::to_value(State::load().unwrap_or_default()).map_err(|e| e.to_string())
        }
        "state_save" => {
            let state: State = arg(args, "state")?;
            state.save().map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        // Where the Swift side keeps what it makes for the desktop.
        "paths" => Ok(json!({
            "data": gloaming_scenes::paths::data_dir(),
            "cache": gloaming_scenes::paths::cache_dir(),
        })),
        "service" => service(handle, args),
        "snapshot" => Ok(handle.map_or(Value::Null, Handle::snapshot)),
        other => Err(format!("no method called {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generators_and_the_gallery_are_listed() {
        let kinds = call(None, "kinds", &Value::Null).unwrap();
        let ids: Vec<&str> = kinds
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, generators::kinds().map(|k| k.id));
        assert_eq!(ids[..3], ["synth", "trip", "neon"]);
        assert_eq!(kinds[0]["options"][0]["names"][0]["title"], "Ridges");
        let gallery = call(None, "gallery", &Value::Null).unwrap();
        let city = gallery
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["key"] == "synth/builtin/City 7")
            .unwrap();
        assert_eq!(city["label"], "Synthwave City 7");
        assert_eq!(city["title"], "Synthwave");
    }

    #[test]
    fn a_scene_is_described_for_the_editor() {
        let args = json!({ "generator": "synth", "settings": {"theme": "city"}, "seed": 7 });
        let d = call(None, "describe", &args).unwrap();
        assert_eq!(d["label"], "Synthwave City 7");
        assert_eq!(d["file_stem"], "synthwave-city-7");
        assert_eq!(d["cycles"], true);
        assert_eq!(d["settings"]["sun_x"], 0.72);
        // Scene, Extras, Time of Day, and the shared Effects.
        assert_eq!(d["groups"].as_array().unwrap().len(), 4);
        let args = json!({ "generator": "trip", "settings": null, "seed": 7 });
        assert_eq!(call(None, "describe", &args).unwrap()["cycles"], false);
        let args = json!({ "generator": "nope", "settings": null, "seed": 7 });
        assert!(call(None, "describe", &args).is_err());
    }

    #[test]
    fn sizes_and_day_cycles() {
        let screens = json!({ "screens": [
            {"id": 1, "x": 0, "y": 0, "width": 1728, "height": 1117, "scale": 2.0}
        ]});
        let sizes = call(None, "sizes", &screens).unwrap();
        assert_eq!(sizes["choices"][0]["label"], "3456 × 2234 · this screen");
        assert_eq!(sizes["choices"][0]["width"], 3456);
        let args = json!({ "generator": "synth", "settings": null, "seed": 7, "dense": 10 });
        let info = call(None, "cycle_info", &args).unwrap();
        assert_eq!(info["frames"], 52);
        assert_eq!(info["sunrise"], "06:45");
    }

    #[test]
    fn saving_follows_the_shared_rules() {
        let args = json!({
            "generator": "synth", "settings": {"theme": "city"}, "seed": 7,
            "origin": {"kind": "own", "name": "Evening"}, "dirty": true,
        });
        let plan = call(None, "save_plan", &args).unwrap();
        assert_eq!(plan["plan"]["plan"], "ask");
        assert_eq!(plan["plan"]["name"], "Evening");
        assert_eq!(
            plan["discard_body"],
            "Your changes to “Evening” will be lost."
        );
        let args = json!({
            "generator": "synth", "settings": {"theme": "city"}, "seed": 7,
            "origin": {"kind": "new"}, "dirty": false,
        });
        let plan = call(None, "save_plan", &args).unwrap();
        assert_eq!(plan["plan"]["plan"], "save_new");
    }
}
