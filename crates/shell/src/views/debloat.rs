//! The page with the switches against what Windows does for its maker.
use super::settings::List;
use crate::debloat::{Do, Is};
use crate::state::{Act, Deed, Menu, Page, What};
use crate::ui::{bytes, g, Kind};
use smooth_core::debloat::{Extra, Fit, Id, State};
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::startup::Now;

/// What a switch is called, what Windows does without it, and what it costs.
pub fn words(id: Id) -> (&'static str, &'static str, &'static str) {
    match id {
        Id::EdgeBoost => {
            (tr("Edge does not load in advance"), tr("Edge starts in the background when you sign in, to open faster later."), tr("Edge opens a little slower, and says that it is managed."))
        }
        Id::EdgeBackground => {
            (tr("Edge ends when you close it"), tr("Edge can go on running after its last window is closed."), tr("While it is closed, its extensions and web apps send no notifications."))
        }
        Id::StartTips => (tr("No tips in the Start menu of Windows"), tr("Windows recommends apps and shortcuts there."), tr("You hear less about new features.")),
        Id::LockTips => (tr("No tips on the lock screen"), tr("Windows writes fun facts and hints over your picture."), tr("If Windows spotlight is your picture, some may stay.")),
        Id::Suggested => (tr("No suggestions from other companies"), tr("Windows suggests their apps in Start, on the lock screen and in tips."), tr("Those of Microsoft can still appear.")),
        Id::Web => {
            (tr("No web results in Windows Search"), tr("Windows looks on the web for what you type there."), tr("It finds only what is on this computer. The search of Smooth stays as it is."))
        }
        Id::AdId => {
            (tr("No advertising ID"), tr("Apps use this number to show ads that follow you."), tr("You see as many ads, only less fitting ones. Switched off again, Windows makes a new number."))
        }
        Id::Recall => {
            (tr("No snapshots for Recall"), tr("Recall saves pictures of your screen. Only Copilot+ PCs have it."), tr("Deletes the snapshots there are, and undo does not bring them back."))
        }
        Id::Telemetry => (
            tr("Only the least diagnostic data"),
            tr("Windows may send Microsoft more than this edition has to."),
            tr("Microsoft learns less about errors. The Windows Insider Program needs more than that."),
        ),
    }
}
/// What an app is called, and what goes with it.
pub fn app(e: Extra) -> (&'static str, &'static str) {
    match e {
        Extra::Widgets => (tr("Widgets"), tr("The board with news and weather in the taskbar of Windows.")),
        Extra::Copilot => ("Microsoft Copilot", tr("The app for the AI of Microsoft.")),
        Extra::Teams => ("Microsoft Teams", tr("The same app for work and for private calls. Both are gone then.")),
        Extra::Clipchamp => ("Microsoft Clipchamp", tr("Edits videos. Projects that are only on this computer are gone then.")),
        Extra::News => ("Microsoft News", tr("Shows news.")),
    }
}

pub fn rows(l: &mut List) {
    let st = l.ui.st;
    if l.searches() {
        // What they are set to is not known here, so this is only the way there.
        for (title, what, _) in Id::ALL.map(words) {
            l.button(title, what, tr("Open"), Act::Open(What::Settings(Page::Debloat)));
        }
        for (title, what) in Extra::ALL.map(app) {
            l.button(title, what, tr("Open"), Act::Open(What::Settings(Page::Debloat)));
        }
        return;
    }
    let all = st.debloat.as_ref();
    let mut buttons = vec![(tr("Refresh"), Kind::Normal, Act::Debloat(Do::Look))];
    if all.is_some_and(|f| f.states.iter().any(|s| s.1 == State::On)) {
        buttons.insert(0, (tr("Undo all"), Kind::Normal, Act::Debloat(Do::AllBack)));
    }
    l.buttons(tr("What Windows does without being asked"), tr("Nothing changes until you switch it on"), &buttons);
    let Some(f) = all else { return l.note(tr("One moment…")) };
    if f.lost {
        l.note(tr("What was changed here before cannot be read. So Smooth does not know which of these it has switched, and cannot put those back."));
    }
    let (back, rest): (Vec<(Id, State)>, Vec<_>) = f.states.iter().copied().partition(|s| s.0.background());
    l.section(tr("Less in the background"));
    l.note(tr("These, and removing apps, are what frees memory."));
    back.into_iter().for_each(|s| switch(l, s.0, s.1));
    l.section(tr("Less advertising and data"));
    l.note(tr("These free next to no memory."));
    rest.into_iter().for_each(|s| switch(l, s.0, s.1));
    l.note(tr("Switched off again, each is exactly as it was before. Some changes show only after Edge was restarted or you have signed in again. Where Windows then says that your organization manages something, that is you."));
    l.section(tr("Apps you can remove"));
    if f.apps.is_empty() {
        l.note(tr("None of them is installed."));
    }
    f.apps.iter().for_each(|a| extra(l, a.0, a.1));
    l.note(tr("An app is removed for you, not for others on this computer. This is no switch: to have it back, install it from the Store. An update of Windows may also bring one back."));
}

fn switch(l: &mut List, id: Id, is: State) {
    let (title, what, cost) = words(id);
    let on = match is {
        State::On => Some(true),
        State::Off | State::Overtaken => Some(false),
        _ => None,
    };
    let settings = tr("Open settings");
    // Where there is nothing to switch, it says why.
    let (says, button) = match is {
        State::Already => (tr("Already so"), false),
        State::Unsure => (tr("Not known by whom"), false),
        State::Odd => (tr("Its switch cannot be read"), false),
        State::Unfit(Fit::Edition) => (tr("Not in Windows Home"), true),
        State::Unfit(_) => (tr("Needs a newer Windows"), false),
        State::Overtaken => (tr("Switched somewhere else since"), false),
        _ => ("", false),
    };
    let admin = if id.admin() && on.is_some() { tr("Asks for an administrator") } else { "" };
    let ctl = if on.is_some() { 42.0 } else { l.ui.p.measure(if button { settings } else { says }, 13.0, 600).ceil() + if button { 32.0 } else { 4.0 } };
    let mark = (!admin.is_empty()).then_some((g::SHIELD, admin));
    let warn = if on.is_some() || button { says } else { "" };
    let cost = &tr("Downside: {}").replace("{}", cost);
    let Some((card, strip)) = l.explained(title, &[what, cost], mark, warn, ctl) else { return };
    let detail = [what, cost, admin, says].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let c = l.ui.c;
    match on {
        Some(on) => {
            let act = if !on && id.asks() { Act::Open(What::Menu(Menu::Sure(Deed::NoRecall))) } else { Act::Debloat(Do::Switch(id, !on)) };
            l.ui.toggle(card, card.right() - strip.right(), 14.0, on, title, act);
            if let Some(s) = l.ui.out.spots.last_mut() {
                s.detail = detail;
            }
        }
        None if button => {
            let at = if id == Id::Telemetry { "ms-settings:privacy-feedback" } else { "ms-settings:privacy" };
            let r = rect(strip.right() - ctl, strip.cy() - 16.0, ctl, 32.0);
            l.ui.button(r, None, settings, Kind::Normal, Act::Url(at.into())).detail = format!("{title}, {detail}");
        }
        None => l.ui.right(says, strip, 13.0, 400, c.dim),
    }
}
fn extra(l: &mut List, e: Extra, is: Is) {
    let (title, what) = app(e);
    let (now, label, act) = match is {
        Is::There(now) => {
            let says = match now {
                Now::Takes(n) => tr("{} now").replace("{}", &bytes(n)),
                Now::Stopped => tr("Not running").into(),
                Now::Unknown => String::new(),
            };
            (says, tr("Remove"), Act::Open(What::Menu(Menu::Sure(Deed::Remove(e)))))
        }
        Is::Going => (tr("One moment…").to_string(), "", Act::None),
        Is::Gone => (tr("Removed. To have it back, install it from the Store.").into(), tr("Open the Store"), Act::Url(e.store())),
    };
    let ctl = if label.is_empty() { 0.0 } else { l.ui.p.measure(label, 13.0, 600).ceil() + 32.0 };
    let both = [what, now.as_str()];
    let Some((_, strip)) = l.explained(title, if now.is_empty() { &both[..1] } else { &both }, None, "", ctl) else { return };
    if !label.is_empty() {
        let r = rect(strip.right() - ctl, strip.cy() - 16.0, ctl, 32.0);
        l.ui.button(r, None, label, Kind::Normal, act).detail = format!("{title}, {what} {now}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_debloat, studio, studio_abroad};
    use crate::state::{Field, State as All};
    use crate::ui::{Ctx, Role, Spot, Ui};
    use crate::views::settings;
    use smooth_core::edit::TextBox;
    use smooth_core::i18n;

    fn seen(gfx: &smooth_compose::Gfx, st: &All, w: f32, rows: impl Fn(&mut List)) -> Vec<Spot> {
        let mut spots = vec![];
        gfx.offscreen(w as u32, 3200, 1.0, |p| {
            let mut ui = Ui::new(p, st, Ctx { apps: 0, monitor: 1, w, h: 3200.0 });
            settings::list(&mut ui, rows);
            spots = ui.out.spots;
        })
        .unwrap();
        spots
    }
    #[test]
    fn every_switch_says_what_it_costs_and_fits() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        st.debloat = Some(stage_debloat());
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for w in [300.0, 380.0, 612.0] {
                gfx.shared.cut();
                let spots = seen(&gfx, &st, w, |l| settings::rows(l, Page::Debloat));
                let cut = gfx.shared.cut();
                assert!(cut.is_empty(), "{} {w}: {cut:?}", l.code);
                let switches: Vec<_> = spots.iter().filter(|s| matches!(s.role, Role::Toggle(_))).collect();
                // What Windows already does, and what does nothing here, is no switch.
                let ids = [Id::EdgeBoost, Id::EdgeBackground, Id::StartTips, Id::LockTips, Id::Suggested, Id::Recall];
                assert_eq!(switches.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ids.map(|i| words(i).0), "{}", l.code);
                for (s, id) in switches.iter().zip(ids) {
                    let (_, what, cost) = words(id);
                    assert!(s.detail.contains(what) && s.detail.contains(cost));
                    assert_eq!(s.detail.contains(tr("Asks for an administrator")), id.admin(), "{id:?}");
                }
                for s in &spots {
                    assert!(s.r.x >= 0.0 && s.r.right() <= w + 0.01, "{} {w} {}: {:?}", l.code, s.label, s.r);
                }
            }
        }
    }
    #[test]
    fn what_cannot_be_known_is_said() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for w in [300.0, 612.0] {
                let mut height = |lost, is| {
                    let states = Id::ALL.map(|id| (id, is)).into();
                    st.debloat = Some(crate::debloat::Found { states, lost, apps: vec![(Extra::Teams, Is::There(Now::Unknown))] });
                    gfx.shared.cut();
                    let spots = seen(&gfx, &st, w, |l| settings::rows(l, Page::Debloat));
                    let cut = gfx.shared.cut();
                    assert!(cut.is_empty(), "{} {w}: {cut:?}", l.code);
                    assert!(!spots.iter().any(|s| matches!(s.role, Role::Toggle(_)) || s.detail.contains(tr("Not running"))));
                    spots.iter().map(|s| s.r.bottom()).fold(0.0, f32::max)
                };
                // The line that says so moves the rest down.
                assert!(height(true, State::Unsure) > height(false, State::Unsure));
            }
        }
    }
    #[test]
    fn what_has_no_way_back_asks_first() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        st.debloat = Some(stage_debloat());
        let acts = |st: &All| seen(&gfx, st, 612.0, |l| settings::rows(l, Page::Debloat)).into_iter().map(|s| s.act).collect::<Vec<_>>();
        let all = acts(&st);
        let sure = |d| Act::Open(What::Menu(Menu::Sure(d)));
        assert!(all.contains(&sure(Deed::NoRecall)) && !all.contains(&Act::Debloat(Do::Switch(Id::Recall, true))));
        assert!(all.contains(&sure(Deed::Remove(Extra::Teams))) && !all.iter().any(|a| matches!(a, Act::Debloat(Do::Remove(_)))));
        // One that is being removed has no button, and one that is gone leads to the Store.
        assert!(!all.contains(&sure(Deed::Remove(Extra::Clipchamp))) && !all.contains(&sure(Deed::Remove(Extra::News))));
        assert!(all.contains(&Act::Url(Extra::News.store())) && all.contains(&Act::Debloat(Do::AllBack)));
        // Back from there it goes at once, and with nothing to put back there is no button for it.
        st.debloat.iter_mut().flat_map(|f| &mut f.states).for_each(|s| s.1 = if s.0 == Id::Recall { State::On } else { State::Off });
        assert!(acts(&st).contains(&Act::Debloat(Do::Switch(Id::Recall, false))));
        st.debloat.iter_mut().flat_map(|f| &mut f.states).for_each(|s| s.1 = State::Off);
        assert!(!acts(&st).contains(&Act::Debloat(Do::AllBack)));
        // Before anything is known, nothing can be switched.
        st.debloat = None;
        assert!(!acts(&st).iter().any(|a| matches!(a, Act::Debloat(d) if *d != Do::Look)));
    }
    #[test]
    fn a_search_leads_to_the_page() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for word in Id::ALL.map(|i| words(i).0).into_iter().chain(["bloatware"]) {
                st.drafts.insert(Field::Find, TextBox::new(word));
                let spots = seen(&gfx, &st, 612.0, |l| settings::found(l, |l| settings::rows(l, Page::Debloat)));
                let found = spots.iter().any(|s| s.act == Act::Open(What::Settings(Page::Debloat)));
                assert!(found, "{} {word}", l.code);
            }
        }
    }
}
