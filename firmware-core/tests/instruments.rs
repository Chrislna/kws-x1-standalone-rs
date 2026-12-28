#![cfg(not(feature = "charging-logs"))]
use firmware_core::{
    buttons::*,
    dips::Detector,
    power_history::*,
    ripple::{SAMPLE_COUNT, Timebase},
    settings::Settings,
    spectrum::{Average, Filter, Options, Spectrum},
};
type Nav = Navigation<false>;
fn press(n: &mut Nav, button: u8, ms: u32) -> Input {
    let mut result = Input::default();
    for (bits, ticks) in [
        (button, (ms / POLL_MS).max(DEFAULT_THRESHOLD.into())),
        (0, DEFAULT_THRESHOLD.into()),
    ] {
        for _ in 0..ticks {
            let (input, command) = n.update(bits);
            assert_eq!(command, None);
            result = input;
        }
    }
    result
}
#[test]
fn auto_single_taps_cycle_each_trace_once_even_at_three_hours() {
    let mut nav = Nav::for_build(Page::Tabs(Tab::Graph), Settings::default());
    nav.set_auto_seconds(10800);
    let picker = Page::Open(Open::Graph(GraphFocus::Trace));
    assert_eq!(press(&mut nav, OK, 40).page, picker);
    for (i, (button, trace, zoom)) in [
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (LEFT, GraphTrace::Power, true),
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        (LEFT, GraphTrace::Current, false),
        (RIGHT, GraphTrace::Power, false),
        (RIGHT, GraphTrace::Voltage, false),
        (RIGHT, GraphTrace::Voltage, true),
        (RIGHT, GraphTrace::Current, false),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (RIGHT, GraphTrace::Current, true),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (RIGHT, GraphTrace::Power, true),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (RIGHT, GraphTrace::Voltage, true),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (RIGHT, GraphTrace::Current, true),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        (RIGHT, GraphTrace::Power, true),
        (RIGHT, GraphTrace::Power, false),
    ]
    .into_iter()
    .enumerate()
    {
        let state = press(&mut nav, button, 40);
        assert_eq!((state.graph_trace, state.voltage_zoom), (trace, zoom));
        assert_eq!(state.page, picker);
        let detail = cfg!(feature = "instruments") && matches!(i, 0 | 7..=9);
        assert_eq!(state.graph_window.is_detail(), detail);
        if !detail {
            assert_eq!(state.graph_window, GraphWindow::Auto);
        }
        assert_eq!((state.csv_toggle, state.graph_reset), (0, 0));
    }
}

#[test]
fn shortcut_guide_wraps_and_never_acts_on_the_examples() {
    use firmware_core::settings::Item;
    let settings = Settings::default();
    let mut nav = Nav::for_build(Page::default(), settings);
    let row = Page::Settings(SettingsFocus::Row(Item::Shortcuts));
    let guide = |p| Page::Settings(SettingsFocus::Shortcuts(p));
    assert_eq!(
        press(&mut nav, BACK, 0).page,
        Page::Settings(SettingsFocus::default())
    );
    assert_eq!(press(&mut nav, LEFT, 0).page, row);
    let mut state = press(&mut nav, OK, 0);
    for page in ShortcutPage::ALL {
        assert_eq!(state.page, guide(page));
        assert!(!state.page.editing());
        for (chord, last) in [
            (OK | LEFT, OK),
            (OK | RIGHT, RIGHT),
            (LEFT | RIGHT, LEFT),
            (BACK | OK, OK),
        ] {
            for (mask, ms) in [(chord, 1800), (last, 100), (0, 100)] {
                for _ in 0..ms / POLL_MS {
                    let (input, command) = nav.update(mask);
                    assert_eq!(command, None);
                    assert_eq!(input.page, guide(page));
                    assert_eq!(input.csv_toggle, 0);
                    assert_eq!(input.graph_reset, 0);
                    assert_eq!(input.settings, settings);
                }
            }
        }
        state = press(&mut nav, OK, 0);
    }
    assert_eq!(state.page, guide(ShortcutPage::Graph));
    assert_eq!(press(&mut nav, LEFT, 1100).page, guide(ShortcutPage::Usb));
    assert_eq!(press(&mut nav, RIGHT, 0).page, guide(ShortcutPage::Graph));
    assert_eq!(press(&mut nav, BACK, 0).page, row);
    assert_eq!(press(&mut nav, BACK, 0).page, Page::default());
    assert_eq!(press(&mut nav, LEFT | RIGHT, 600).csv_toggle, 1);
}

#[cfg(feature = "instruments")]
mod saved_recording {
    use super::*;
    use firmware_core::settings::NextBoot;

    const CURVE: Page = Page::Open(Open::Graph(GraphFocus::Csv(GraphTrace::Voltage)));
    const fn options(action: CsvAction) -> Page {
        Page::Open(Open::Graph(GraphFocus::Options(
            GraphTrace::Voltage,
            action,
        )))
    }
    const fn asks(action: CsvAction) -> Page {
        Page::Open(Open::Graph(GraphFocus::Confirm(
            GraphTrace::Voltage,
            action,
        )))
    }
    fn open() -> Nav {
        let mut nav = Nav::for_build(Page::Tabs(Tab::Graph), Settings::default());
        nav.csv_ready = true;
        press(&mut nav, OK | LEFT, 650);
        assert_eq!(press(&mut nav, RIGHT, 0).page, CURVE);
        nav
    }
    /// Hold `keys`; the last state and every command on the way.
    fn hold(nav: &mut Nav, keys: u8, ms: u32) -> (Input, Vec<PdCommand>) {
        let mut commands = vec![];
        let mut last = Input::default();
        for _ in 0..ms / POLL_MS {
            let (input, command) = nav.update(keys);
            last = input;
            commands.extend(command);
        }
        (last, commands)
    }
    /// At the question for `action`, with every button released.
    fn asked(action: CsvAction) -> Nav {
        let mut nav = open();
        // The hold that opens the options picks none, however long it lasts.
        let (input, _) = hold(&mut nav, OK, 10_000);
        assert_eq!(input.page, options(CsvAction::Summary));
        hold(&mut nav, 0, 200);
        assert_eq!(press(&mut nav, RIGHT, 0).page, options(CsvAction::Export));
        if action == CsvAction::Erase {
            assert_eq!(press(&mut nav, RIGHT, 0).page, options(CsvAction::Erase));
            assert_eq!(press(&mut nav, RIGHT, 0).page, options(CsvAction::Summary));
            assert_eq!(press(&mut nav, LEFT, 0).page, options(CsvAction::Erase));
        }
        assert_eq!(press(&mut nav, OK, 0).page, asks(action));
        // The question waits for a clear release.
        hold(&mut nav, 0, 200);
        nav
    }
    fn untouched(input: Input) {
        assert_eq!(
            (input.csv_erase, input.csv_free, input.csv_toggle),
            (0, 0, 0)
        );
        assert_eq!((input.graph_reset, input.reset_hold), (0, 0));
        assert_eq!(input.settings, Settings::default());
    }

    #[test]
    fn the_summary_opens_with_ok_and_only_returns_to_the_options() {
        const SUMMARY: Page = Page::Open(Open::Graph(GraphFocus::Summary(GraphTrace::Voltage)));
        let mut nav = open();
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        for leave in [OK, BACK] {
            assert_eq!(press(&mut nav, OK, 0).page, SUMMARY);
            for keys in [LEFT, RIGHT] {
                let (input, commands) = hold(&mut nav, keys, 3_000);
                assert_eq!((input.page, commands), (SUMMARY, vec![]));
                hold(&mut nav, 0, 200);
            }
            let input = press(&mut nav, leave, 0);
            assert_eq!(input.page, options(CsvAction::Summary));
            untouched(input);
        }
        // Held for long, OK does no more than a tap.
        press(&mut nav, OK, 0);
        let (long, commands) = hold(&mut nav, OK, 5_000);
        let (end, _) = hold(&mut nav, 0, 200);
        assert_eq!((end.page, commands), (options(CsvAction::Summary), vec![]));
        untouched(long);
        untouched(end);
        // Without a recording there is nothing to add up.
        nav.csv_ready = false;
        assert_eq!(press(&mut nav, OK, 0).page, CURVE);
    }

    #[test]
    fn only_a_fresh_full_hold_accepts_and_anything_else_returns_to_the_curve() {
        for action in [CsvAction::Export, CsvAction::Erase] {
            // Almost two seconds fill the bar; letting go goes back.
            let mut nav = asked(action);
            let (almost, commands) = hold(&mut nav, OK, 1_900);
            assert_eq!((almost.page, almost.csv_erase), (asks(action), 0));
            assert!(
                (8..12).contains(&almost.reset_hold),
                "{}",
                almost.reset_hold
            );
            assert_eq!(commands, []);
            let (left, _) = hold(&mut nav, 0, 200);
            assert_eq!(left.page, CURVE);
            untouched(left);
            // Every other button goes back too, at once or during the hold, and
            // does nothing else.
            for keys in [
                BACK,
                LEFT,
                RIGHT,
                OK | BACK,
                OK | LEFT,
                OK | RIGHT,
                LOG_CHORD,
            ] {
                for held in [0, 1_500] {
                    let mut nav = asked(action);
                    hold(&mut nav, OK, held);
                    let (_, commands) = hold(&mut nav, keys, 3_000);
                    let (end, _) = hold(&mut nav, 0, 200);
                    assert_eq!((end.page, commands), (CURVE, vec![]), "{keys} {held}");
                    untouched(end);
                }
            }
        }
    }

    /// The other data is offered only when there is some, on its own without a
    /// recording, and has its own request.
    #[test]
    fn other_data_is_freed_apart_from_the_recording() {
        let mut nav = open();
        nav.csv_other = true;
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        for action in [
            CsvAction::Export,
            CsvAction::Erase,
            CsvAction::Free,
            CsvAction::Summary,
        ] {
            assert_eq!(press(&mut nav, RIGHT, 0).page, options(action));
        }
        assert_eq!(press(&mut nav, LEFT, 0).page, options(CsvAction::Free));
        for ready in [true, false] {
            nav.csv_ready = ready;
            assert_eq!(press(&mut nav, OK, 0).page, asks(CsvAction::Free));
            hold(&mut nav, 0, 200);
            // Letting go early asks for nothing.
            hold(&mut nav, OK, 1_900);
            let (left, commands) = hold(&mut nav, 0, 200);
            assert_eq!((left.page, commands), (CURVE, vec![]));
            untouched(left);
            // Without a recording it is the only one, and the first.
            nav.csv_ready = false;
            hold(&mut nav, OK, 600);
            assert_eq!(hold(&mut nav, 0, 200).0.page, options(CsvAction::Free));
            for key in [LEFT, RIGHT] {
                assert_eq!(press(&mut nav, key, 0).page, options(CsvAction::Free));
            }
        }
        press(&mut nav, OK, 0);
        hold(&mut nav, 0, 200);
        let (done, commands) = hold(&mut nav, OK, 9_000);
        assert_eq!((done.page, commands), (CURVE, vec![]));
        assert_eq!((done.csv_free, done.csv_erase), (1, 0));
        assert_eq!(done.settings, Settings::default());
        // Once it is gone there is nothing to ask.
        nav.csv_other = false;
        hold(&mut nav, 0, 200);
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        assert_eq!(press(&mut nav, OK, 0).page, CURVE);
        assert_eq!(hold(&mut nav, 0, 200).0.csv_free, 1);
    }

    #[test]
    fn erasing_is_asked_for_once() {
        let mut nav = asked(CsvAction::Erase);
        let (done, commands) = hold(&mut nav, OK, 9_000);
        assert_eq!((done.page, done.csv_erase, commands), (CURVE, 1, vec![]));
        let (end, _) = hold(&mut nav, 0, 200);
        assert_eq!((end.page, end.csv_erase, end.csv_free), (CURVE, 1, 0));
        assert_eq!(end.settings, Settings::default());
        // A tap still leaves the curve.
        assert_eq!(press(&mut nav, OK, 0).page, Page::Tabs(Tab::Graph));
    }

    #[test]
    fn an_export_restarts_once_and_back_calls_it_off() {
        let mut nav = asked(CsvAction::Export);
        let (done, commands) = hold(&mut nav, OK, 9_000);
        assert_eq!(commands, [PdCommand::Restart]);
        assert_eq!((done.page, done.csv_erase), (asks(CsvAction::Export), 0));
        assert_eq!(done.settings.next_boot, NextBoot::ExportCsv);
        assert_eq!(done.settings.resume, None);
        // Nothing asks again while it waits for the power to go.
        for keys in [0, OK, 0] {
            let (input, commands) = hold(&mut nav, keys, 4_000);
            assert_eq!((input.page, input.reset_hold), (asks(CsvAction::Export), 0));
            assert_eq!(input.settings.next_boot, NextBoot::ExportCsv);
            assert_eq!(commands, []);
        }
        let (back, commands) = hold(&mut nav, BACK, 100);
        assert_eq!((back.page, commands), (CURVE, vec![]));
        assert_eq!(back.settings, Settings::default());
    }

    #[test]
    fn options_ask_nothing_without_a_recording_and_back_climbs_one_level() {
        let mut nav = open();
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        press(&mut nav, RIGHT, 0);
        nav.csv_ready = false;
        let (gone, commands) = hold(&mut nav, OK, 100);
        assert_eq!(commands, []);
        assert_eq!(gone.page, options(CsvAction::Export));
        assert_eq!(hold(&mut nav, 0, 200).0.page, CURVE);
        // A long press opens the question as a tap does, and does not answer it.
        nav.csv_ready = true;
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        press(&mut nav, RIGHT, 0);
        let (long, commands) = hold(&mut nav, OK, 5_000);
        assert_eq!((long.page, commands), (asks(CsvAction::Export), vec![]));
        hold(&mut nav, 0, 200);
        assert_eq!(press(&mut nav, BACK, 0).page, CURVE);
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        assert_eq!(press(&mut nav, BACK, 0).page, CURVE);
        assert_eq!(press(&mut nav, BACK, 0).page, Page::Tabs(Tab::Graph));
        // From the options, the record chord stops what is running.
        press(&mut nav, OK | LEFT, 650);
        hold(&mut nav, OK, 600);
        hold(&mut nav, 0, 200);
        assert_eq!(press(&mut nav, LOG_CHORD, 650).csv_toggle, 1);
    }

    #[test]
    fn the_export_request_lasts_one_boot_and_survives_the_restart() {
        let mut settings = Settings::default();
        settings.set_next_boot(NextBoot::ExportCsv, None);
        let mut read = Settings::decode(settings.encode()).unwrap();
        read.prepare_protocols();
        assert_eq!(read.next_boot, NextBoot::ExportCsv);
        assert!(!read.next_boot.silent());
        read.finish_boot();
        assert_eq!(read, Settings::default());
    }
}
#[test]
fn saved_curve_is_read_only_and_keeps_live_graph_controls_independent() {
    let graph = Page::Tabs(Tab::Graph);
    let mut nav = Nav::for_build(graph, Settings::default());
    let saved = |t| Page::Open(Open::Graph(GraphFocus::Csv(t)));
    let start = press(&mut nav, OK | LEFT, 650);
    assert_eq!(start.page, saved(GraphTrace::Power));
    assert_eq!(start.graph_window, GraphWindow::Auto);
    assert_eq!(start.graph_reset, 0);
    assert_eq!(start.csv_toggle, 0);
    assert_eq!(press(&mut nav, RIGHT, 0).page, saved(GraphTrace::Voltage));
    assert_eq!(press(&mut nav, RIGHT, 0).page, saved(GraphTrace::Current));
    assert_eq!(press(&mut nav, LEFT, 0).page, saved(GraphTrace::Voltage));
    let blocked = press(&mut nav, LEFT | RIGHT, 650);
    assert_eq!(blocked.csv_toggle, 0);
    assert_eq!(blocked.page, saved(GraphTrace::Voltage));
    let live = press(&mut nav, BACK, 0);
    assert_eq!(live.page, graph);
    assert_eq!(live.graph_trace, GraphTrace::Power);
    assert_eq!(live.graph_window, GraphWindow::Auto);
    assert_eq!(live.graph_reset, 0);
    assert_eq!(press(&mut nav, LEFT | RIGHT, 650).csv_toggle, 1);
    // Stagger the chord and release the two buttons separately.
    for (keys, ticks) in [(OK, 5), (OK | LEFT, 1200 / POLL_MS), (LEFT, 10)] {
        for _ in 0..ticks {
            assert_eq!(nav.update(keys).1, None);
        }
    }
    let snapshot = press(&mut nav, 0, 0);
    assert_eq!(snapshot.page, saved(GraphTrace::Power));
    assert_eq!(snapshot.csv_toggle, 1);
    assert_eq!(snapshot.graph_reset, 0);
    assert_eq!(press(&mut nav, OK, 0).page, graph);
    assert_eq!(
        press(&mut nav, OK | RIGHT, 650).page,
        Page::Open(Open::Graph(GraphFocus::History))
    );
}

#[test]
fn automatic_timeline_counts_gaps_and_restarts_at_nonzero_uptime() {
    let mut h = History::default();
    let start = 123_456_789;
    let reading = Some(Sample {
        mv: 5000,
        ma: 200,
        mw: 1000,
    });
    h.sample(start, reading);
    h.sample(start + 47_000, reading);
    assert_eq!(h.auto_span().seconds(), 47);
    assert_eq!(h.recent(GraphWindow::Auto).flatten().count(), 2);
    h.sample(start + 12_000_000, reading);
    assert!(h.auto_span().rolling());
    assert_eq!(h.auto_span().seconds(), 10_800);
    h = History::default();
    h.sample(start + 12_000_500, reading);
    assert_eq!(h.auto_span().seconds(), 0);
    assert_eq!(h.recent(GraphWindow::Auto).flatten().count(), 1);
}

#[test]
fn auto_snapshot_keeps_its_fast_timeline_after_sixty_seconds() {
    let mut h = History::default();
    let mut pos = Cursors::default();
    let mut f = Frozen::default();
    pos.start();
    for i in 0..301 {
        h.sample(
            190 + i * 200,
            Some(Sample {
                mv: 5000,
                ma: 200,
                mw: 1000 + i as u32,
            }),
        );
        if i >= 299 {
            f.update(
                &h,
                GraphWindow::Auto,
                GraphTrace::Power,
                Some(pos),
                190 + i * 200,
            );
        }
    }
    assert_eq!(f.auto.age_ms(299, f.block_phase), 59_800);
    assert_eq!(f.auto.width_ms, 59_800);
    assert_eq!(f.value(299), Some(1000));
    assert_eq!(f.value(0), Some(1299));
    assert_eq!(h.auto_span().width_ms, 60_000);
    assert_eq!(h.recent(GraphWindow::Auto).flatten().count(), 301);
}

#[test]
fn auto_replaces_only_whole_expired_seconds_at_every_phase() {
    let mut h = History::default();
    for i in 0..=54_010_u64 {
        let reading = Sample {
            mv: 5000,
            ma: 200,
            mw: 1000 + (i % 5) as u32 * 10,
        };
        h.sample(i * 200, Some(reading));
        if !(300..=315).contains(&i)
            && !(2995..=3010).contains(&i)
            && !(50995..=51010).contains(&i)
            && i < 53995
        {
            continue;
        }
        let span = h.auto_span();
        let phase = h.block_phase();
        let mut values: Vec<_> = h.recent(GraphWindow::Auto).collect();
        values.reverse();
        let n = span.fast_points();
        for (offset, slot) in values[..n].iter().enumerate() {
            assert_eq!(
                slot.unwrap().mw,
                1000 + ((i - offset as u64) % 5) as u32 * 10
            );
            assert_eq!(span.age_ms(offset, phase), offset as u32 * 200);
        }
        let seconds = (i as usize / 5).min(600) - 60;
        for (j, slot) in values[n..n + seconds].iter().enumerate() {
            assert_eq!(slot.unwrap().mw, 1020);
            assert_eq!(
                span.age_ms(n + j, phase),
                61_000 + (i % 5) as u32 * 200 + j as u32 * 1000
            );
        }
        let blocks = (i as usize / 5).saturating_sub(600).div_ceil(30).min(340);
        let valid = n + seconds + blocks;
        assert!(values[valid..].iter().all(Option::is_none));
        assert!(
            values[n + seconds..valid]
                .iter()
                .all(|v| v.unwrap().mw == 1020)
        );
        if i <= 54000 {
            assert_eq!(span.age_ms(valid - 1, phase), span.width_ms);
        }
        assert_eq!(h.max(GraphWindow::Auto).unwrap().mw, 1040);
        assert_eq!(h.recent(GraphWindow::Sec30).flatten().count(), 150);
    }
}

#[test]
fn auto_frozen_history_keeps_both_joins_while_live_phase_changes() {
    let mut h = History::default();
    let mut f = Frozen::default();
    let mut p = Cursors::default();
    p.start();
    for i in 0..=3013 {
        h.sample(
            i * 200,
            Some(Sample {
                mv: 5000,
                ma: 200,
                mw: i as u32,
            }),
        );
    }
    f.update(&h, GraphWindow::Auto, GraphTrace::Power, Some(p), 602600);
    let fast = f.auto.fast_points();
    let block = f.auto.block_start();
    assert_eq!(f.value(fast - 1), Some(2710));
    assert_eq!(f.value(fast), Some(2707));
    assert_eq!(f.value(block), Some(7));
    assert_eq!(f.auto.age_ms(block, f.block_phase), 602600);
    p.history = Some(GraphWindow::Min1);
    h.sample(700000, None);
    f.update(&h, GraphWindow::Auto, GraphTrace::Power, Some(p), 700000);
    assert_eq!(f.value(0), Some(3013));
    assert_eq!(f.auto.fast_points(), fast);
    p.a = 300;
    p.pan_with_tail(false, false, true, f.oldest(), fast as u16);
    assert_eq!(p.a, 304);
    p.pan_with_tail(false, false, true, f.oldest(), fast as u16);
    assert_eq!(p.a, 310);
    p.pan_with_tail(false, true, true, f.oldest(), fast as u16);
    p.pan_with_tail(false, true, true, f.oldest(), fast as u16);
    assert_eq!(p.a, 274);
}

#[test]
fn auto_history_uses_fixed_zoom_and_returns_to_auto_without_reset_or_csv_change() {
    let mut nav = Nav::for_build(Page::Tabs(Tab::Graph), Settings::default());
    nav.set_auto_seconds(2244);
    press(&mut nav, OK, 0);
    press(&mut nav, OK, 0);
    assert_eq!(press(&mut nav, OK, 0).graph_window, GraphWindow::Auto);
    let hist = press(&mut nav, OK | RIGHT, 650);
    assert_eq!(hist.cursors.history, Some(GraphWindow::Hour1));
    assert_eq!(
        press(&mut nav, OK, 0).cursors.history,
        Some(GraphWindow::Min30)
    );
    let live = press(&mut nav, BACK, 0);
    assert_eq!(live.graph_window, GraphWindow::Auto);
    assert_eq!(live.graph_reset, 0);
    assert_eq!(live.csv_toggle, 0);
    assert_eq!(press(&mut nav, OK, 2200).graph_reset, 1);
}

#[test]
fn cursors_preserve_the_reset_counter_and_never_request_power() {
    for pass in [true, false] {
        let mut nav = Nav::for_build(Page::Tabs(Tab::Graph), Settings::default());
        nav.set_passthrough(pass);
        nav.set_history_limit(300);
        press(&mut nav, OK, 0);
        press(&mut nav, RIGHT, 0);
        assert!(press(&mut nav, RIGHT, 0).voltage_zoom);
        press(&mut nav, OK, 0);
        let a = press(&mut nav, OK, 2200);
        assert_eq!(a.page, Page::Open(Open::Graph(GraphFocus::CursorA)));
        assert_eq!(a.graph_reset, 0);
        assert_eq!(press(&mut nav, LEFT, 0).cursors.a, 1);
        assert!(press(&mut nav, LEFT, 1200).cursors.a > 2);
        let b = press(&mut nav, OK, 0);
        assert_eq!(b.page, Page::Open(Open::Graph(GraphFocus::CursorB)));
        assert_eq!(b.cursors.a, b.cursors.b);
        let next = press(&mut nav, RIGHT, 0);
        assert_eq!(next.cursors.a, next.cursors.b + 1);
        assert_eq!(press(&mut nav, OK, 2200).graph_reset, 0);
        assert_eq!(press(&mut nav, OK, 0).page, Page::Tabs(Tab::Graph));
        press(&mut nav, OK, 0);
        press(&mut nav, OK, 650);
        assert_eq!(press(&mut nav, BACK, 0).page, Page::Tabs(Tab::Graph));
        assert_eq!(press(&mut nav, OK, 2200).graph_reset, 1);
    }
}
#[test]
fn history_pans_and_zooms_without_resetting_recording_or_live_window() {
    let graph = Page::Tabs(Tab::Graph);
    let hist = Page::Open(Open::Graph(GraphFocus::History));
    let mut nav = Nav::for_build(graph, Settings::default());
    nav.set_history_limit(779);
    press(&mut nav, OK, 0);
    press(&mut nav, OK, 0);
    for _ in 0..4 {
        press(&mut nav, RIGHT, 0);
    }
    assert_eq!(press(&mut nav, OK, 0).graph_window, GraphWindow::Min2);
    let csv = press(&mut nav, LEFT | RIGHT, 650).csv_toggle;
    assert_eq!(csv, 1);
    press(&mut nav, OK, 75);
    // A normal short OK opened the selector. Back out before the chord.
    press(&mut nav, BACK, 0);
    let entry = press(&mut nav, OK | RIGHT, 650);
    assert_eq!(entry.page, hist);
    assert_eq!(entry.cursors.history, Some(entry.graph_window));
    assert_eq!(press(&mut nav, LEFT, 0).cursors.a, 1);
    assert_eq!(press(&mut nav, RIGHT, 0).cursors.a, 0);
    press(&mut nav, OK, 0);
    assert_eq!(
        press(&mut nav, OK, 0).cursors.history,
        Some(GraphWindow::Hour3)
    );
    assert_eq!(press(&mut nav, LEFT, 3000).cursors.a, 779);
    for span in [
        GraphWindow::Hour2,
        GraphWindow::Hour1,
        GraphWindow::Min30,
        GraphWindow::Min10,
        GraphWindow::Min5,
        GraphWindow::Min2,
        GraphWindow::Min1,
    ] {
        let zoom = press(&mut nav, OK, 0);
        assert_eq!(zoom.cursors.history, Some(span));
        assert_eq!(zoom.cursors.a, 779);
    }
    assert_eq!(
        press(&mut nav, OK, 650).page,
        Page::Open(Open::Graph(GraphFocus::CursorA))
    );
    assert_eq!(press(&mut nav, OK, 0).cursors.b, 779);
    assert_eq!(press(&mut nav, RIGHT, 0).cursors.b, 778);
    let back = press(&mut nav, OK, 0);
    assert_eq!(back.page, hist);
    assert_eq!(back.cursors.a, 778);
    let live = press(&mut nav, BACK, 0);
    assert_eq!(live.page, graph);
    assert_eq!(live.graph_window, entry.graph_window);
    assert_eq!(live.csv_toggle, csv);
    assert_eq!(live.graph_reset, 0);
    press(&mut nav, OK, 0);
    assert_eq!(press(&mut nav, OK, 650).cursors.history, None);
    press(&mut nav, LEFT, 0);
    let from_a = press(&mut nav, OK, 650);
    assert_eq!(from_a.page, hist);
    assert_eq!(from_a.cursors.a, 1);
}

#[test]
fn history_from_fast_graph_uses_seconds_and_preserves_fast_cursors() {
    let graph = Page::Tabs(Tab::Graph);
    let mut nav = Nav::for_build(graph, Settings::default());
    press(&mut nav, OK, 0);
    press(&mut nav, OK, 0);
    press(&mut nav, RIGHT, 0);
    press(&mut nav, RIGHT, 0);
    assert_eq!(press(&mut nav, OK, 0).graph_window, GraphWindow::Sec30);
    // Stagger the chord and release one key before the other.
    for (keys, polls) in [(OK, 6), (OK | RIGHT, 650 / POLL_MS), (RIGHT, 6)] {
        for _ in 0..polls {
            assert_eq!(nav.update(keys).1, None);
        }
    }
    let input = press(&mut nav, 0, 0);
    assert_eq!(input.cursors.history, Some(GraphWindow::Min1));
    assert_eq!(input.graph_reset, 0);
    assert_eq!(input.csv_toggle, 0);
    assert_eq!(press(&mut nav, LEFT, 900).cursors.a, 0);
    assert_eq!(press(&mut nav, BACK, 0).graph_window, GraphWindow::Sec30);
    press(&mut nav, OK, 0);
    press(&mut nav, OK, 650);
    assert_eq!(press(&mut nav, OK, 650).cursors.history, None);
    assert_eq!(press(&mut nav, LEFT, 0).cursors.a, 1);
}

#[test]
fn history_crosses_the_resolution_change_in_both_directions() {
    let mut pos = Cursors::default();
    pos.history = Some(GraphWindow::Hour1);
    pos.a = 599;
    pos.pan(false, false, true, 939);
    assert_eq!(pos.a, 600);
    pos.pan(false, false, true, 939);
    assert_eq!(pos.a, 612);
    pos.pan(false, true, false, 939);
    pos.pan(false, true, true, 939);
    assert_eq!(pos.a, 600);
    pos.pan(false, true, true, 939);
    assert_eq!(pos.a, 240);
    pos.pan(false, true, true, 939);
    assert_eq!(pos.a, 0);
}

#[test]
fn history_reuses_original_snapshot_when_live_ring_has_rolled_over() {
    let mut h = History::default();
    let mut pos = Cursors::default();
    let mut f = Frozen::default();
    pos.start();
    for s in 0..=2700 {
        h.sample(
            s * 1000,
            Some(Sample {
                mv: 5000,
                ma: 200,
                mw: if s == 7 { 4200 } else { 1000 },
            }),
        );
    }
    f.update(&h, GraphWindow::Min2, GraphTrace::Power, Some(pos), 2700000);
    assert_eq!(f.oldest(), 669);
    assert_eq!(f.value(669), None);
    for s in 2701..=14400 {
        h.sample(
            s * 1000,
            Some(Sample {
                mv: 5000,
                ma: 0,
                mw: 0,
            }),
        );
    }
    pos.history = Some(GraphWindow::Min5);
    f.update(
        &h,
        GraphWindow::Min2,
        GraphTrace::Power,
        Some(pos),
        14400000,
    );
    assert_eq!(f.value(669), Some(4200));
    assert_eq!(f.now, 2700000);
    assert_eq!(f.value(0), Some(1000));
    assert_eq!(h.latest().unwrap().mw, 0);
}

#[test]
fn all_windows_freeze_without_stalling_history_or_filling_gaps() {
    let mut h = History::default();
    for i in 0..=108000 {
        h.sample(
            i * 100,
            if i % 900 > 500 {
                None
            } else {
                Some(Sample {
                    mv: 5000,
                    ma: 800,
                    mw: 4000,
                })
            },
        );
    }
    let mut f = Frozen::default();
    let mut p = Cursors::default();
    for window in GraphWindow::ALL {
        p.start();
        f.update(&h, window, GraphTrace::Power, Some(p), 10800000);
        for (i, s) in h.recent(window).enumerate() {
            assert_eq!(f.value(window.points() - i - 1), s.map(|r| r.mw));
        }
        for _ in 0..700 {
            p.move_by(window, false, false, true);
        }
        assert_eq!(usize::from(p.a), window.points() - 1);
        assert_eq!(f.value(window.points()), None);
    }
    assert_eq!(f.value(0), None);
    h.sample(
        10860000,
        Some(Sample {
            mv: 9000,
            ma: 1000,
            mw: 9000,
        }),
    );
    h.sample(10861000, None);
    f.update(&h, GraphWindow::Hour3, GraphTrace::Power, Some(p), 10861000);
    assert_eq!(f.value(0), None);
    p.start();
    f.update(&h, GraphWindow::Hour3, GraphTrace::Power, Some(p), 10861000);
    assert_eq!(f.value(0), Some(9000));
}
#[test]
fn zoom_covers_real_extremes() {
    for min in (0..=65535).step_by(101) {
        for max in [min, (min + 81).min(65535), 65535] {
            let (low, high) = voltage_range(min, max);
            assert!(low <= min && high >= max && high - low >= 200);
            assert_eq!((high - low) % 5, 0);
        }
    }
}
#[test]
fn dips_require_a_stable_reference_recover_with_hysteresis_and_rearm() {
    let mut d = Detector::default();
    for i in 0..=10 {
        d.sample(i * 100, Some(5000));
    }
    assert_eq!(d.reference(), Some(5000));
    for (i, v) in [4510, 4500, 4321, 4650, 4750].into_iter().enumerate() {
        d.sample(1100 + i as u64 * 100, Some(v));
    }
    assert!(!d.active());
    assert_eq!(d.count, 1);
    let e = d.last.unwrap();
    assert_eq!((e.minimum, e.span_ms, e.truncated), (4321, 200, false));
    for i in 16..=40 {
        d.sample(i * 100, Some(4000));
    }
    assert_eq!(d.count, 2);
    assert_eq!(d.reference(), Some(4000));
    assert!(d.last.unwrap().truncated);
    d.sample(4100, None);
    d.sample(4200, Some(3000));
    assert_eq!(d.count, 2);
    assert_eq!(d.reference(), None);
}
#[test]
fn discontinuities_do_not_turn_into_dips() {
    let mut d = Detector::default();
    for i in 0..=12 {
        d.sample(i * 100, Some(20000));
    }
    d.sample(2300, Some(5000));
    assert_eq!(d.count, 0);
    for i in 24..=34 {
        d.sample(i * 100, Some(5000));
    }
    d.sample(3500, Some(4000));
    d.sample(3600, None);
    assert_eq!(d.count, 1);
    assert_eq!(d.last.unwrap().span_ms, 0);
    assert!(d.last.unwrap().truncated);
    assert!(!d.active());
}
#[test]
fn controls_cycle_and_separate_resets() {
    let mut n = Nav::for_build(Page::Tabs(Tab::Spectrum), Settings::default());
    assert_eq!(press(&mut n, OK, 0).page.tab(), Some(Tab::Spectrum));
    for value in [4, 8, 16, 1] {
        assert_eq!(press(&mut n, RIGHT, 0).fft.average.frames(), value);
    }
    press(&mut n, OK, 0);
    assert!(press(&mut n, RIGHT, 1000).fft.hold);
    assert_eq!(press(&mut n, OK, 650).fft.generation, 1);
    assert_eq!(press(&mut n, OK, 0).page, Page::Tabs(Tab::Spectrum));
    let mut n = Nav::for_build(Page::Tabs(Tab::Stats), Settings::default());
    assert_eq!(press(&mut n, OK, 0).page, Page::Open(Open::Dips));
    let reset = press(&mut n, OK, 650);
    assert_eq!((reset.dips_reset, reset.graph_reset), (1, 0));
    assert_eq!(press(&mut n, OK, 0).page, Page::Tabs(Tab::Stats));
}
#[test]
fn fft_uses_common_gain_and_discards_old_peaks_after_reset_or_retime() {
    let tone = |bin: f32, amp: f32| {
        std::array::from_fn(|i| {
            (2000. + amp * (std::f32::consts::TAU * i as f32 * bin / SAMPLE_COUNT as f32).sin())
                .round() as u16
        })
    };
    let loud = tone(40., 900.);
    let quiet = tone(200., 300.);
    let mut scratch = [0.; SAMPLE_COUNT];
    let mut filter = Filter::default();
    let mut options = Options::default();
    let t = Timebase::Us20;
    assert_eq!(
        filter.capture(&loud, &mut scratch, t, options),
        Spectrum::new(&loud, &mut scratch)
    );
    options.hold = true;
    filter.capture(&loud, &mut scratch, t, options);
    let s = filter.capture(&quiet, &mut scratch, t, options);
    assert_eq!(s.envelope.iter().max(), Some(&255));
    assert!((84..=86).contains(s.bars.iter().max().unwrap()));
    options.generation += 1;
    let s = filter.capture(&quiet, &mut scratch, t, options);
    assert_eq!(s.bars, s.envelope);
    options.average = Average::Four;
    filter.capture(&loud, &mut scratch, t, options);
    let blended = filter.capture(&quiet, &mut scratch, t, options);
    assert_eq!(blended.peaks[0], Some(40 * 16));
    let reset = filter.capture(&quiet, &mut scratch, Timebase::Us30, options);
    assert_eq!(reset.peaks[0], Some(200 * 16));
    assert_eq!(reset.bars, reset.envelope);
}

#[test]
fn graph_header_uses_fresh_values_and_clears_on_missing_input() {
    let mut d = GraphReadout::default();
    let mut h = History::default();
    let a = Some(Sample {
        mv: 9000,
        ma: 3000,
        mw: 27000,
    });
    let b = Some(Sample {
        mv: 5000,
        ma: 1000,
        mw: 5000,
    });
    h.sample(10, a);
    assert!(d.update(10, h.live(), GraphTrace::Voltage));
    h.sample(120, b);
    assert_eq!(h.live(), b);
    assert_eq!(h.recent(GraphWindow::Sec10).last().flatten(), a);
    assert!(!d.update(120, h.live(), GraphTrace::Voltage));
    assert_eq!(d.sample, a);
    assert!(d.update(250, h.live(), GraphTrace::Voltage));
    assert_eq!(d.sample, b);
    assert!(d.update(280, None, GraphTrace::Voltage));
    assert_eq!(d.sample, None);
    assert!(d.update(300, b, GraphTrace::Voltage));
    let c = Some(Sample {
        mv: 5000,
        ma: 2000,
        mw: 10000,
    });
    assert!(!d.update(500, c, GraphTrace::Voltage));
    assert_eq!(d.sample, c);
    assert!(d.update(750, b, GraphTrace::Current));
    assert!(d.update(1000, a, GraphTrace::Power));
}

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[test]
fn detail_has_its_own_span_and_keeps_csv_history_and_cursors() {
    use GraphWindow::*;
    let graph = Page::Tabs(Tab::Graph);
    let mut nav = Nav::for_build(graph, Settings::default());
    nav.set_history_limit(740);
    nav.set_auto_seconds(10800);
    nav.set_auto_fast(301);
    let csv = press(&mut nav, LEFT | RIGHT, 650).csv_toggle;
    assert_ne!(csv, 0);
    press(&mut nav, OK, 40);
    let d = press(&mut nav, LEFT, 40);
    assert_eq!(
        (d.graph_trace, d.graph_window),
        (GraphTrace::Power, Detail60)
    );
    press(&mut nav, OK, 40);
    for expected in [Detail10, Detail30, Detail60, Detail10] {
        assert_eq!(press(&mut nav, RIGHT, 40).graph_window, expected);
    }
    assert_eq!(press(&mut nav, OK, 40).page, graph);
    let hist = press(&mut nav, OK | RIGHT, 700);
    assert_eq!(hist.page, Page::Open(Open::Graph(GraphFocus::History)));
    assert_eq!(hist.graph_source(), Auto);
    let back = press(&mut nav, BACK, 40);
    assert_eq!(back.graph_source(), Detail10);
    press(&mut nav, OK, 40);
    let a = press(&mut nav, OK, 1800);
    assert_eq!(a.page, Page::Open(Open::Graph(GraphFocus::CursorA)));
    assert_eq!(a.graph_source(), Detail10);
    assert_eq!(press(&mut nav, LEFT, 40).cursors.a, 1);
    press(&mut nav, BACK, 40);
    press(&mut nav, OK, 40);
    assert_eq!(press(&mut nav, RIGHT, 40).graph_window, Auto);
    press(&mut nav, OK, 40);
    press(&mut nav, LEFT, 40);
    assert_eq!(press(&mut nav, OK, 40).graph_window, Hour3);
    press(&mut nav, OK, 40);
    for trace in [GraphTrace::Power, GraphTrace::Current, GraphTrace::Voltage] {
        let d = press(&mut nav, LEFT, 40);
        assert_eq!((d.graph_trace, d.graph_window), (trace, Detail10));
    }
    let zoom = press(&mut nav, LEFT, 40);
    assert_eq!((zoom.graph_window, zoom.voltage_zoom), (Hour3, true));
    assert_eq!((zoom.graph_reset, zoom.csv_toggle), (0, csv));
}
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[test]
fn fast_detail_shows_only_retained_peaks_without_losing_auto() {
    use GraphWindow::*;
    let mut h = History::default();
    let load = |v: u32| {
        Some(Sample {
            mv: 5000,
            ma: (v / 5) as u16,
            mw: v,
        })
    };
    // Include a sustained second at 40 W and a single 40 W sample 70 s
    // ago. AUTO retains the latter as a 16.6 W average (one of ten).
    h.sample(0, load(0));
    for i in 1..=54000u64 {
        let power = match 54000 - i {
            396..=400 | 350 => 40000,
            220 => 25000,
            100 => 20000,
            45 => 15000,
            _ => 14000,
        };
        h.sample(i * 200, load(power));
        let sustained = (396..=400).contains(&(54000 - i));
        h.sample(i * 200 + 15, load(if sustained { 40000 } else { 14000 }));
    }
    let auto = h.recent(Auto).collect::<Vec<_>>();
    assert_eq!(h.max(Auto).unwrap().mw, 40000);
    assert!(auto.iter().flatten().any(|v| v.mw == 16600));
    for (window, n, peak) in [
        (Detail10, 50, 15000),
        (Detail30, 150, 20000),
        (Detail60, 300, 25000),
    ] {
        assert_eq!(window.points(), n);
        assert_eq!(h.recent(window).flatten().count(), n);
        assert_eq!(h.max(window).unwrap().mw, peak);
        assert_eq!(window.age_ms(n - 1, 0), n as u32 * 200 - 200);
        let mut f = Frozen::default();
        f.update(
            &h,
            window,
            GraphTrace::Power,
            Some(Cursors::default()),
            10800015,
        );
        assert_eq!(f.oldest() as usize, n - 1);
        assert_eq!(f.value(45), Some(15000));
        assert_eq!(f.value(n), None);
    }
    assert_eq!(auto, h.recent(Auto).collect::<Vec<_>>());
    assert_eq!(h.auto_span().seconds(), 10800);
    h.sample(10860000, load(13500));
    assert_eq!(h.recent(Detail60).flatten().count(), 1);
    assert_eq!(h.max(Detail60).unwrap().mw, 13500);
}

#[test]
fn auto_skips_only_empty_padding_across_all_three_resolutions() {
    for start in [0u64, 199, 390, 512, 730, 999] {
        let mut h = History::default();
        for elapsed in [
            0, 10_000, 59_800, 60_000, 60_999, 61_000, 599_000, 600_000, 601_000, 630_000,
            10_201_000, 10_800_000, 11_999_000,
        ] {
            for phase in 0..5 {
                let t = start + elapsed + phase * 200;
                // Two boundaries can overlap. Never feed an earlier timestamp.
                if t < h.newest_ms(GraphWindow::Auto) {
                    continue;
                }
                h.sample(
                    t,
                    Some(Sample {
                        mv: 5000,
                        ma: 125,
                        mw: 625,
                    }),
                );
                let span = h.auto_span();
                let n = span.plot_points(h.block_phase());
                let empty = GraphWindow::Auto.points() - n;
                assert!(
                    h.recent(GraphWindow::Auto).take(empty).all(|s| s.is_none()),
                    "start {start} t {t} span {span:?} n {n} phase {}",
                    h.block_phase()
                );
                if t == start + 10_000 {
                    assert_eq!(n, 51);
                }
            }
        }
    }
}

#[cfg(feature = "instruments")]
#[test]
fn summary_reuses_the_frozen_selection_and_back_returns_to_b() {
    let graph = Page::Tabs(Tab::Graph);
    let mut nav = Nav::for_build(graph, Settings::default());
    nav.set_history_limit(100);
    press(&mut nav, OK, 40);
    press(&mut nav, OK, 650);
    press(&mut nav, LEFT, 40);
    press(&mut nav, OK, 40);
    let normal = press(&mut nav, RIGHT, 40);
    assert_eq!((normal.cursors.a, normal.cursors.b), (1, 0));
    let summary = press(&mut nav, OK, 650);
    assert!(summary.cursors.summary);
    assert_eq!(summary.graph_reset, 0);
    assert_eq!(summary.csv_toggle, 0);
    let back = press(&mut nav, BACK, 40);
    assert_eq!(back.cursors, normal.cursors);
    assert_eq!(back.page, normal.page);
    assert_eq!(press(&mut nav, OK, 40).page, graph);
}
