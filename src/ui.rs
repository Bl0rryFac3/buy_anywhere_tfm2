//! A single optional row inside Options > Competition.
use crate::{cell, dialog, Mode, REQUEST};
use mod_api_stable::*;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering::*};
static FRAME: AtomicU32 = AtomicU32::new(0);
static PAINT: AtomicU8 = AtomicU8::new(255);

const ROW: &str = r##"ba_shop:empty {
 width:1160px; height:58px;
 #title:label { @"asset/base/style/main#label"; width:245px; height:31px;
  size:16; align_y:Center; text:"Item Purchases"; ignore_event:true; }
 #track:color { x:253px; width:856px; height:31px;
  rounding:Uniform { rounding:7; } color:#4a4c56ff; stroke:1;
  back_color:#00000000; ignore_event:true; }
 #fountain:color_selectable { @"asset/base/style/main#strategy_option";
  x:255px; y:2px; width:424px; height:27px; }
 #anywhere:color_selectable { @"asset/base/style/main#strategy_option";
  x:683px; y:2px; width:424px; height:27px; }
 #note:label { @"asset/base/style/main#label";
  x:255px; y:34px; width:852px; height:20px;
  size:14; align_y:Center; color:#b4c3d6ff; ignore_event:true; }
}"##;

fn click(ctx: &mut StableClient<'_>) {
    let Some(e) = ctx.ui_current_event() else {
        return;
    };
    if !matches!(e.kind, Some(UiEventKindV1::Click) | None) {
        return;
    }
    let mode = if e.path.ends_with(".fountain") {
        Mode::Fountain
    } else if e.path.ends_with(".anywhere") {
        Mode::Anywhere
    } else {
        return;
    };
    // The host only supplies save access during the following update.
    REQUEST.store(mode as u8, Release);
}

pub fn sync(ctx: &mut StableClient<'_>, selected: Mode, editable: bool) {
    let Some(dialog) = dialog::showing(ctx, FRAME.fetch_add(1, Relaxed)) else {
        PAINT.store(255, Relaxed);
        return;
    };
    let contents = format!("{dialog}.contents");
    let row = format!("{contents}.ba_shop");
    let fresh = !ctx.ui_exists(&row);
    if fresh && !ctx.ui_spawn_source(&contents, ROW) {
        return;
    }
    let visible = dialog::competition_up(ctx, &dialog);
    ctx.ui_set_visible(&row, visible);
    let state = selected as u8 + if editable { 0 } else { 2 };
    let last = PAINT.swap(state, Relaxed);
    if !fresh && last == state {
        return;
    }
    for (mode, name) in [
        (Mode::Fountain, "Fountain Only"),
        (Mode::Anywhere, "Buy Anywhere"),
    ] {
        let path = format!("{row}.{}", mode.as_str());
        if fresh || last == 255 {
            ctx.ui_register_path_events(&path, click);
        }
        let style = if mode == selected {
            cell::style("#ecfbf8ff", "#0f5b4dff", 0, "#ecfbf8ff", "#0f5b4dff", 16)
        } else {
            cell::style("#00000000", "#a3a9b6ff", 0, "#303741ff", "#ffffffff", 16)
        };
        ctx.ui_set_properties(&path, &format!(r#"{style} text:"{name}";"#));
    }
    let note = if !editable {
        "Change this rule between matches in your single-player career."
    } else if selected == Mode::Anywhere {
        "Both teams can buy and upgrade items anywhere on the map."
    } else {
        "Both teams must return to the fountain to buy or upgrade items."
    };
    ctx.ui_set_properties(&format!("{row}.note"), &format!(r#"text:"{note}";"#));
}
