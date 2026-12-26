//! INSTRUMENTS answers an arrow on its press. Everything else must end as when
//! arrows act on release: chords, PD selections, short taps and bounces.
#![cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{
    buttons::*,
    power_history::GraphTrace,
    ripple::Timebase,
    settings::{Item, NextBoot, Settings},
};

type Nav = Navigation<false>;

/// Longer than any debounce, so nothing of a press is left.
const IDLE: u32 = 6;
const HELD: u32 = 60; // 600 ms, past every 500 ms chord and long press

fn nav(page: Page) -> Nav {
    let mut nav = Nav::for_build(page, Settings::default());
    nav.set_selectable(true);
    nav.set_cable_test(true, false);
    nav.set_list_end(20);
    nav.set_history_limit(500);
    nav
}

fn feed(nav: &mut Nav, keys: u8, samples: u32) -> Vec<PdCommand> {
    (0..samples).filter_map(|_| nav.update(keys).1).collect()
}

/// The shown page; looking takes one more sample, on a copy.
fn page(nav: &Nav) -> Page {
    let mut copy = *nav;
    copy.update(0).0.page
}

fn info(detail: Detail) -> Page {
    Page::Tabs(Tab::detail(detail))
}

fn pages() -> Vec<Page> {
    let settings = |focus| Page::Settings(focus);
    let mut pages = vec![
        Page::Groups(Tab::Overview),
        Page::Groups(Tab::Fixed),
        Page::Groups(Tab::detail(Detail::Charger)),
        Page::Open(Open::Fixed),
        Page::Open(Open::Pps(PpsFocus::Voltage)),
        Page::Open(Open::Pps(PpsFocus::Current)),
        Page::Open(Open::Avs),
        Page::Open(Open::Dips),
        Page::Open(Open::Detail {
            page: Detail::Charger,
            top: 3,
        }),
        Page::Open(Open::Graph(GraphFocus::Trace)),
        Page::Open(Open::Graph(GraphFocus::Window)),
        Page::Open(Open::Graph(GraphFocus::Csv(GraphTrace::Power))),
        Page::Open(Open::Ripple(RippleFocus::Time)),
        Page::Open(Open::Ripple(RippleFocus::Scale)),
        Page::Open(Open::Ripple(RippleFocus::Capture)),
        Page::Open(Open::Ripple(RippleFocus::Single)),
        settings(SettingsFocus::Row(Item::Brightness)),
        settings(SettingsFocus::Brightness),
        settings(SettingsFocus::Rotation),
        settings(SettingsFocus::EnergyMemory),
        settings(SettingsFocus::TimerMode),
        settings(SettingsFocus::CsvInterval),
    ];
    pages.extend(ShortcutPage::ALL.map(|guide| settings(SettingsFocus::Shortcuts(guide))));
    for group in Group::ALL {
        pages.extend(group.available(false).map(Page::Tabs));
    }
    pages
}

#[test]
fn an_arrow_acts_40_ms_into_its_press_and_only_once() {
    for (key, there) in [(RIGHT, Tab::Lines), (LEFT, Tab::Spectrum)] {
        let mut nav = nav(Page::Tabs(Tab::Overview));
        feed(&mut nav, key, 3);
        assert_eq!(page(&nav), Page::Tabs(Tab::Overview));
        feed(&mut nav, key, 1);
        assert_eq!(page(&nav), Page::Tabs(there));
        // Neither a long hold on tabs nor the release adds a step.
        feed(&mut nav, key, 200);
        feed(&mut nav, 0, IDLE);
        assert_eq!(page(&nav), Page::Tabs(there));
    }
}

#[test]
fn a_held_arrow_steps_once_and_then_repeats() {
    let list = |top| {
        Page::Open(Open::Detail {
            page: Detail::Charger,
            top,
        })
    };
    let mut nav = nav(list(3));
    for (samples, top) in [(4, 4), (45, 4), (2, 5), (10, 6), (10, 7)] {
        feed(&mut nav, RIGHT, samples);
        assert_eq!(page(&nav), list(top));
    }
    feed(&mut nav, 0, IDLE);
    assert_eq!(page(&nav), list(7));
}

/// Taps of every length and order end alike, however late the arrow acted.
#[test]
fn quick_and_slow_taps_end_alike() {
    let mut random = 0x2545_f491_u32;
    let mut next = |below: u32| {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random % below
    };
    for start in pages() {
        for _ in 0..40 {
            let (mut quick, mut slow) = (nav(start), nav(start));
            for _ in 0..12 {
                let key = [LEFT, RIGHT, LEFT, RIGHT, OK, BACK][next(6) as usize];
                // OK's hold already shows on some pages after 200 ms.
                let samples = 4 + next(if key == OK { 14 } else { 40 });
                // Three samples end before an arrow would act on its press.
                let commands = [
                    (&mut quick, 3, IDLE + next(5)),
                    (&mut slow, samples, IDLE + next(5)),
                ]
                .map(|(nav, held, idle)| {
                    let mut commands = feed(nav, key, held);
                    commands.extend(feed(nav, 0, idle));
                    commands
                });
                assert_eq!(commands[0], commands[1], "{start:?}");
                assert_eq!(quick, slow, "{start:?}");
            }
        }
    }
}

/// Whichever button of a chord comes first, and however long before the other,
/// it ends as if both had been pressed together.
#[test]
fn chords_end_alike_whichever_button_comes_first() {
    let local = |page: &Page| {
        matches!(
            page,
            Page::Tabs(Tab::Graph) | Page::Settings(SettingsFocus::Shortcuts(_))
        ) || matches!(page, Page::Tabs(tab) if tab.same(Tab::detail(Detail::Charger)))
            || matches!(
                page,
                Page::Open(Open::Detail {
                    page: Detail::Charger,
                    ..
                })
            )
    };
    for start in pages() {
        for (chord, arrow) in [
            (LOG_CHORD, LEFT),
            (LOG_CHORD, RIGHT),
            (SNAPSHOT_CHORD, RIGHT),
            (OK | LEFT, LEFT),
        ] {
            if chord == OK | LEFT && !local(&start) {
                continue;
            }
            for held in [2, 20, HELD] {
                for last in [arrow, chord & !arrow] {
                    let run = |early: u32| {
                        let mut nav = nav(start);
                        let mut commands = feed(&mut nav, arrow, early);
                        commands.extend(feed(&mut nav, chord, held));
                        commands.extend(feed(&mut nav, last, 3));
                        commands.extend(feed(&mut nav, 0, IDLE));
                        (nav, commands)
                    };
                    let together = run(0);
                    for early in 1..45 {
                        assert_eq!(run(early), together, "{start:?} {chord:#b} {early} {held}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_page_reached_with_the_arrow_still_down_starts_no_chord_of_its_own() {
    // Left from Cable shows Charger, where OK + Left would start the 5 A test.
    let mut nav_ = nav(info(Detail::Cable));
    assert!(feed(&mut nav_, LEFT, 10).is_empty());
    assert_eq!(page(&nav_), info(Detail::Charger));
    feed(&mut nav_, OK | LEFT, HELD);
    feed(&mut nav_, 0, IDLE);
    assert_ne!(nav_.update(0).0.settings.next_boot, NextBoot::CableTest);
    // Left from Stats shows Graph, where it would open the saved curve.
    let mut nav_ = nav(Page::Tabs(Tab::Stats));
    feed(&mut nav_, LEFT, 10);
    assert_eq!(page(&nav_), Page::Tabs(Tab::Graph));
    feed(&mut nav_, OK | LEFT, HELD);
    assert_eq!(page(&nav_), Page::Tabs(Tab::Graph));
}

#[test]
fn power_selections_and_rotation_still_act_on_release() {
    for (open, step) in [
        (Open::Fixed, PdCommand::StepFixed(1)),
        (Open::Pps(PpsFocus::Voltage), PdCommand::PpsVoltage(20)),
        (Open::Pps(PpsFocus::Current), PdCommand::PpsCurrent(50)),
        (Open::Avs, PdCommand::AvsVoltage(100)),
    ] {
        let mut nav = nav(Page::Open(open));
        assert_eq!(feed(&mut nav, RIGHT, 45), []);
        assert_eq!(feed(&mut nav, 0, IDLE), [step]);
    }
    let mut nav = nav(Page::Settings(SettingsFocus::Rotation));
    feed(&mut nav, RIGHT, 45);
    assert_eq!(nav.update(RIGHT).0.settings, Settings::default());
    feed(&mut nav, 0, IDLE);
    assert_ne!(nav.update(0).0.settings, Settings::default());
}

#[test]
fn a_held_capture_survives_a_chord_that_starts_with_an_arrow() {
    let mut nav = nav(Page::Open(Open::Ripple(RippleFocus::Capture)));
    feed(&mut nav, RIGHT, 4);
    assert!(nav.update(RIGHT).0.ripple_hold);
    feed(&mut nav, 0, IDLE);
    for (keys, samples) in [(LEFT, 20), (LOG_CHORD, HELD), (0, IDLE)] {
        for _ in 0..samples {
            let input = nav.update(keys).0;
            assert!(input.ripple_hold);
            assert_eq!(input.ripple_timebase, Timebase::default());
        }
    }
    assert_eq!(nav.update(0).0.csv_toggle, 1);
}

#[test]
fn glitches_do_nothing_and_bounces_count_once() {
    let mut nav_ = nav(Page::Tabs(Tab::Overview));
    for _ in 0..50 {
        feed(&mut nav_, RIGHT, 1);
        feed(&mut nav_, 0, 1);
    }
    assert_eq!(page(&nav_), Page::Tabs(Tab::Overview));
    // Every 40 ms bounce pattern around a press and around its release.
    for pattern in 0u8..16 {
        for held in [0, 3, 20] {
            let mut nav_ = nav(Page::Tabs(Tab::Overview));
            let bounce = |nav: &mut Nav| {
                for bit in 0..4 {
                    nav.update(if pattern >> bit & 1 != 0 { RIGHT } else { 0 });
                }
            };
            bounce(&mut nav_);
            feed(&mut nav_, RIGHT, 2 + held);
            // Released contacts settle within 20 ms.
            for bit in 0..2 {
                nav_.update(if pattern >> bit & 1 != 0 { RIGHT } else { 0 });
            }
            feed(&mut nav_, 0, IDLE);
            assert_eq!(page(&nav_), Page::Tabs(Tab::Lines), "{pattern:#b} {held}");
        }
    }
}

#[test]
fn one_arrow_straight_after_the_other_counts_both() {
    // The second one acts on its press too, once the first is released.
    let mut nav_ = nav(Page::Tabs(Tab::Energy));
    for (key, there) in [
        (RIGHT, Tab::Graph),
        (LEFT, Tab::Energy),
        (RIGHT, Tab::Graph),
        (RIGHT, Tab::Graph),
    ] {
        feed(&mut nav_, key, 6);
        assert_eq!(page(&nav_), Page::Tabs(there));
    }
    for first in 2..30 {
        for second in 2..30 {
            let mut nav = nav(Page::Tabs(Tab::Energy));
            feed(&mut nav, RIGHT, first);
            feed(&mut nav, LEFT, second);
            feed(&mut nav, 0, IDLE);
            assert_eq!(page(&nav), Page::Tabs(Tab::Energy), "{first} {second}");
        }
    }
}
