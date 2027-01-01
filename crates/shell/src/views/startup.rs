//! The page with what starts with Windows.
use super::settings::List;
use crate::startup::Do;
use crate::state::Act;
use crate::ui::{bytes, g, Kind};
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::startup::{Back, Entry, Now};

pub fn rows(l: &mut List) {
    let st = l.ui.st;
    let all = st.startup.as_deref();
    let back = all.is_some_and(|a| a.iter().any(|e| e.back == Back::Yes));
    let mut buttons = vec![(tr("Refresh"), Kind::Normal, Act::Startup(Do::Look))];
    if back {
        buttons.insert(0, (tr("Undo all"), Kind::Normal, Act::Startup(Do::AllBack)));
    }
    l.buttons(tr("Programs that start when you sign in"), tr("The same switches as in Task Manager"), &buttons);
    l.section(tr("Yours"));
    match all {
        None => l.note(tr("One moment…")),
        Some(a) if !a.iter().any(Entry::mine) => l.note(tr("Nothing here yet")),
        Some(a) => a.iter().filter(|e| e.mine()).for_each(|e| entry(l, e)),
    }
    l.note(tr("Switched off, a program stays where it is and can still be opened. It only does not start by itself the next time you sign in."));
    l.section(tr("For everybody on this computer"));
    l.button(tr("Asks for an administrator"), tr("These switches apply to everybody"), tr("Open Task Manager"), Act::Startup(Do::TaskManager));
    all.unwrap_or_default().iter().filter(|e| !e.mine()).for_each(|e| entry(l, e));
    l.section(tr("Not in this list"));
    l.button(tr("Apps from the Store"), tr("Windows has their switches in its settings"), tr("Open settings"), Act::Url("ms-settings:startupapps".into()));
    l.note(tr("Services and scheduled tasks are not listed here either."));
}

/// What it takes, if anybody can tell.
fn says(e: &Entry) -> String {
    match e.now {
        Now::Unknown => String::new(),
        Now::Stopped => tr("Not running").into(),
        Now::Takes(n) if e.shared => tr("{} together").replace("{}", &bytes(n)),
        Now::Takes(n) => tr("{} now").replace("{}", &bytes(n)),
    }
}
fn entry(l: &mut List, e: &Entry) {
    const GAP: f32 = 12.0;
    let Some(key) = e.key.clone() else { return };
    let why = match e {
        e if e.on.is_none() => tr("Its switch cannot be read"),
        e if e.gone => tr("The file was moved or deleted"),
        e if e.far => tr("On another computer"),
        e if e.back == Back::Overtaken => tr("Switched somewhere else since"),
        _ => "",
    };
    let wide = |t: &str, size, weight| if t.is_empty() { 0.0 } else { l.ui.p.measure(t, size, weight).ceil() + 2.0 };
    let mut now = says(e);
    // Not just on and off, which could as well be whether it is running.
    let on = e.on.map_or("", |on| if on { tr("Starts") } else { tr("Does not start") });
    let switch = e.on;
    let admin = switch.is_some() && !e.mine();
    let undo = if e.back == Back::Yes { wide(tr("Undo"), 13.0, 600) + 28.0 } else { 0.0 };
    let (told, last) = (wide(&now, 12.5, 400), if switch.is_some() { 42.0 } else { wide(on, 13.0, 400).max(42.0) });
    let sign = if admin { 16.0 } else { 0.0 };
    let mut sum = [told, undo, sign, last].iter().filter(|w| **w > 0.0).map(|w| w + GAP).sum::<f32>() - GAP;
    let mut parts = vec![why, &e.path];
    // Where not all of it fits next to each other, what it takes goes to the other words.
    let room = l.width() - 32.0;
    let taken = if sum > room { std::mem::take(&mut now) } else { String::new() };
    if !taken.is_empty() {
        sum -= told + GAP;
        parts.insert(0, &taken);
    }
    let sub = parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    // Nobody is asked for the picture of something that is on another computer.
    let icon = (!e.far && !e.gone).then_some(e.path.as_str());
    let Some((card, strip)) = l.entry(icon, &e.name, &sub, sum) else { return };
    let c = l.ui.c;
    let mut q = strip;
    let detail = [now.as_str(), &sub, if admin { tr("Asks for an administrator") } else { "" }].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
    match switch {
        Some(on) => {
            l.ui.toggle(if strip.h < card.h { rect(card.x, strip.y, card.w, strip.h) } else { card }, card.right() - strip.right(), 14.0, on, &e.name, Act::Startup(Do::Switch(key.clone(), !on)));
            if let Some(s) = l.ui.out.spots.last_mut() {
                s.detail.clone_from(&detail);
            }
        }
        None => l.ui.right(on, q, 13.0, 400, c.dim),
    }
    q.cut_right(last + GAP);
    if admin {
        l.ui.p.icon(g::SHIELD, q.cut_right(sign).center(16.0, 16.0), 13.0, c.accent);
        q.cut_right(GAP);
    }
    if undo > 0.0 {
        let r = q.cut_right(undo);
        l.ui.button(rect(r.x, r.cy() - 15.0, undo, 30.0), None, tr("Undo"), Kind::Normal, Act::Startup(Do::Back(key))).detail = e.name.clone();
        q.cut_right(GAP);
    }
    l.ui.right(&now, q, 12.5, 400, c.dim);
}

#[cfg(test)]
mod tests {
    use crate::render::{demo, stage_startup, studio_abroad};
    use crate::startup::Do;
    use crate::state::*;
    use crate::ui::{Ctx, Role, Spot, Ui};
    use crate::views::settings::{self, List};
    use smooth_core::edit::TextBox;
    use smooth_core::i18n::{self, tr};
    use smooth_core::startup::{Back, Key, Place};

    fn seen(gfx: &smooth_compose::Gfx, st: &State, w: f32, rows: impl Fn(&mut List)) -> Vec<Spot> {
        let mut spots = vec![];
        gfx.offscreen(w as u32, 1600, 1.0, |p| {
            let mut ui = Ui::new(p, st, Ctx { apps: 0, monitor: 1, w, h: 1600.0 });
            settings::list(&mut ui, rows);
            spots = ui.out.spots;
        })
        .unwrap();
        spots
    }
    fn page(gfx: &smooth_compose::Gfx, st: &State, w: f32) -> Vec<Spot> {
        seen(gfx, st, w, |l| settings::rows(l, Page::Startup))
    }
    #[test]
    fn what_is_for_everybody_says_that_an_administrator_is_asked() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for w in [300.0, 380.0, 612.0] {
                st.startup = Some(stage_startup());
                // Three that start the same program.
                st.startup.iter_mut().flatten().take(3).for_each(|e| e.shared = true);
                gfx.shared.cut();
                let spots = page(&gfx, &st, w);
                let cut: Vec<String> = gfx.shared.cut().into_iter().filter(|t| !t.contains(r":\")).collect();
                assert!(cut.is_empty(), "{} {w}: {cut:?}", l.code);
                let switches: Vec<_> = spots.iter().filter(|s| matches!(s.role, Role::Toggle(_))).collect();
                assert_eq!(switches.len(), 6, "{} {w}", l.code);
                let together = tr("{} together").replace("{}", "").trim().to_string();
                assert!(switches.iter().any(|s| s.detail.contains(&together)), "{}", l.code);
                for s in &switches {
                    let Act::Startup(Do::Switch(k, _)) = &s.act else { panic!("{:?}", s.act) };
                    assert_eq!(s.detail.contains(tr("Asks for an administrator")), !k.place.mine(), "{k:?}");
                }
                // The button to take it back lies on the card, and is the one that is hit.
                let back = spots.iter().position(|s| matches!(s.act, Act::Startup(Do::Back(_)))).unwrap();
                let under = spots.iter().position(|s| s.act == Act::Startup(Do::Switch(Key::new(Place::Run, "Harbour Mail"), true))).unwrap();
                assert!(back > under);
                assert_eq!(spots.iter().filter(|s| matches!(s.act, Act::Startup(Do::Back(_) | Do::AllBack))).count(), 3);
                for s in &spots {
                    assert!(s.r.x >= 0.0 && s.r.right() <= w + 0.01, "{} {w} {}: {:?}", l.code, s.label, s.r);
                }
                // With nothing to take back, there is no button for it.
                st.startup.iter_mut().flatten().for_each(|e| (e.back, e.on) = (Back::Overtaken, None));
                let spots = page(&gfx, &st, w);
                assert!(!spots.iter().any(|s| matches!(s.act, Act::Startup(Do::Back(_) | Do::AllBack | Do::Switch(..)))));
            }
        }
    }
    #[test]
    fn a_search_finds_the_page_without_its_list() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            st.drafts.insert(Field::Find, TextBox::new(tr("Startup apps")));
            let spots = seen(&gfx, &st, 612.0, |l| {
                settings::found(l, |l| {
                    l.about(tr("Startup apps"), Act::Open(What::Settings(Page::Startup)));
                    settings::rows(l, Page::Startup);
                })
            });
            assert!(spots.iter().any(|s| s.act == Act::Open(What::Settings(Page::Startup))), "{}", l.code);
        }
    }
}
