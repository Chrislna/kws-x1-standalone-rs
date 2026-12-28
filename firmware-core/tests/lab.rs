#![cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{buttons::*, lab::*, power_history::*, ripple::*, settings::Settings};
fn load(ma: u16) -> Sample {
    Sample {
        mv: 5000,
        ma,
        mw: u32::from(ma) * 5,
    }
}
fn feed(s: &mut Session, start: u64, stop: u64, ma: u16) {
    for t in (start..=stop).step_by(100) {
        s.sample(t, Some(load(ma)), Config::default(), false);
    }
}
#[test]
fn idle_alone_never_arms() {
    let mut s = Session::default();
    feed(&mut s, 100, 90000, 22);
    assert!(!s.armed && !s.done);
    feed(&mut s, 90100, 94000, 80);
    feed(&mut s, 94100, 180000, 22);
    assert!(!s.armed && !s.done);
}
#[test]
fn only_contiguous_low_readings_can_finish() {
    let mut s = Session::default();
    feed(&mut s, 100, 5400, 500);
    assert!(s.armed);
    feed(&mut s, 5500, 61200, 22);
    s.sample(61300, None, Config::default(), false);
    feed(&mut s, 61400, 70000, 22);
    feed(&mut s, 72000, 131900, 22);
    assert!(!s.done);
    feed(&mut s, 132000, 133000, 22);
    assert!(s.done);
    assert_eq!(s.event(0).unwrap().kind, Kind::Done);
    feed(&mut s, 133100, 138100, 500);
    assert!(s.armed && !s.done);
    assert_eq!(s.event(0).unwrap().kind, Kind::Resume);
    s.sample(
        138200,
        Some(load(20)),
        Config {
            end: 0,
            ..Default::default()
        },
        false,
    );
    assert!(!s.armed && !s.done);
}
#[test]
fn energy_splits_at_minute_boundary_and_ignores_outages() {
    let mut s = Session::default();
    feed(&mut s, 100, 60200, 1200);
    assert_eq!(s.total, 6000 * 60100);
    assert_eq!(s.avg_mw(), 6000);
    assert_eq!(s.above, s.measured);
    assert_eq!(s.interval, [600000, 360000000, 0, 0]);
    feed(&mut s, 70000, 80000, 0);
    assert_eq!(s.measured, 70100);
    assert_eq!(s.active, 60100);
    assert_eq!(s.avg_mw(), 5144);
    s.sample(
        80100,
        Some(load(200)),
        Config {
            watts: 20,
            ..Default::default()
        },
        false,
    );
    assert_eq!((s.compared, s.above), (100, 0));
    feed(&mut s, 500000, 500100, 0);
    assert_eq!(s.interval, [0; 4]);
}
#[test]
fn newest_sixteen_events_and_no_jump_after_history_reset() {
    let mut s = Session::default();
    let mut h = History::default();
    for i in 1..=64 {
        let p = Some(load(30));
        s.sample(i * 100, p, Config::default(), i % 2 == 0);
        h.sample(i * 100, p);
    }
    assert_eq!(s.count, 16);
    assert_eq!(s.event(15).unwrap().ms, 3400);
    assert!(s.event(16).is_none());
    // 32 dips so far, so number 28 is the fifth newest.
    let t = s.target(28, &h);
    assert_eq!((t.newest, t.count, t.event), (32, 16, 28));
    assert_eq!(t.trace, GraphTrace::Voltage);
    assert_eq!(
        h.auto_span()
            .age_ms(usize::from(t.point.unwrap()), h.block_phase()),
        800
    );
    let mut fresh = History::default();
    fresh.sample(6500, Some(load(30)));
    assert_eq!(s.target(0, &fresh).point, None);
}
#[test]
fn a_new_event_never_replaces_the_selected_one() {
    let mut s = Session::default();
    let h = History::default();
    let mut c = Controls {
        panel: Panel::Events,
        edit: 1,
        ..Controls::default()
    };
    // One dip every 200 ms: number n starts at n * 200 ms.
    let dips = |s: &mut Session, range: core::ops::RangeInclusive<u64>| {
        for n in range {
            s.sample(n * 200 - 100, Some(load(30)), Config::default(), false);
            s.sample(n * 200, Some(load(30)), Config::default(), true);
        }
    };
    let shown = |s: &Session, c: Controls| s.event(s.position(c.event).unwrap()).unwrap().ms;
    assert_eq!(s.position(0), None);
    c.step(false, s.target(c.event, &h));
    assert_eq!(c.event, 0);

    dips(&mut s, 1..=5);
    assert_eq!(shown(&s, c), 1000);
    c.step(false, s.target(c.event, &h));
    c.step(false, s.target(c.event, &h));
    assert_eq!((c.event, shown(&s, c)), (3, 600));
    dips(&mut s, 6..=18);
    assert_eq!((s.position(c.event), shown(&s, c)), (Some(15), 600));
    // Once dropped, the oldest one kept takes its place and stays reachable.
    dips(&mut s, 19..=25);
    assert_eq!(shown(&s, c), 2000);
    c.step(false, s.target(c.event, &h));
    assert_eq!((c.event, shown(&s, c)), (10, 2000));
    c.step(true, s.target(c.event, &h));
    assert_eq!(shown(&s, c), 2200);
    for _ in 0..30 {
        c.step(true, s.target(c.event, &h));
    }
    assert_eq!((c.event, shown(&s, c)), (25, 5000));
}
#[test]
fn a_dip_keeps_its_lowest_reading() {
    let mut s = Session::default();
    let mut read = |ms, mv, dip| {
        let sample = Some(Sample { mv, ma: 30, mw: 0 });
        s.sample(ms, sample, Config::default(), dip);
    };
    for (ms, mv, dip) in [
        (100, 5000, false),
        (200, 4400, true),
        (300, 3700, true),
        (400, 4200, true),
        (500, 5000, false),
        (600, 4450, true),
        (700, 5000, false),
    ] {
        read(ms, mv, dip);
    }
    let dip = |ms, value| Event {
        ms,
        kind: Kind::Dip,
        value,
        before: 5000,
    };
    assert_eq!(s.count, 2);
    assert_eq!(s.event(0), Some(dip(600, 4450)));
    assert_eq!(s.event(1), Some(dip(300, 3700)));
}
#[test]
fn transient_and_persistent_events_are_distinct() {
    let mut s = Session::default();
    feed(&mut s, 100, 600, 22);
    feed(&mut s, 700, 800, 400);
    feed(&mut s, 900, 1200, 600);
    assert_eq!(s.count, 1);
    assert_eq!(s.event(0).unwrap().value, 600);
    for t in (1300..=1800).step_by(100) {
        s.sample(
            t,
            Some(Sample {
                mv: 9000,
                ma: 600,
                mw: 5400,
            }),
            Config::default(),
            false,
        );
    }
    assert_eq!(s.event(0).unwrap().kind, Kind::Voltage);
}
#[test]
fn single_shot_requires_real_edge_and_reference() {
    let mut samples = [1900; SAMPLE_COUNT];
    samples[512..].fill(2100);
    let run = |edge, mv, reference| {
        analyze_triggered(
            &samples,
            Timebase::Us20,
            300,
            Trigger {
                edge,
                mv,
                single: true,
                generation: 7,
            },
            reference,
        )
    };
    let r = run(Edge::Rise, 10, Some(1300));
    assert_eq!(r.shot, Some((7, Some(1300))));
    assert_eq!(r.trace[0].min, 1900);
    assert_eq!(r.trace.last().unwrap().max, 2100);
    assert!(!run(Edge::Rise, 100, Some(1300)).triggered);
    assert!(!run(Edge::Fall, 0, Some(1300)).triggered);
    assert!(!run(Edge::Rise, 0, None).triggered);
    samples.reverse();
    let r = analyze_triggered(
        &samples,
        Timebase::Us20,
        300,
        Trigger {
            edge: Edge::Fall,
            mv: -5,
            single: true,
            generation: 8,
        },
        Some(1300),
    );
    assert!(r.shot.is_some());
}
#[test]
fn dim_can_be_disabled_and_recovers_on_a_key() {
    let c = Config::default();
    assert_eq!(c.backlight(95, 119), 95);
    assert_eq!(c.backlight(95, 120), 20);
    assert_eq!(c.backlight(95, 0), 95);
    assert_eq!(Config { dim: 0, ..c }.backlight(95, 1200), 95);
    assert_eq!(Config { dim_to: 5, ..c }.backlight(95, 120), 5);
    let night = Config { night: true, ..c };
    assert_eq!((night.backlight(95, 0), night.backlight(95, 120)), (10, 5));
    assert_eq!(Config { dim: 0, ..night }.backlight(95, 1200), 10);
    // Neither brightens a screen set to 5%.
    for c in [c, night] {
        assert_eq!((c.backlight(5, 0), c.backlight(5, 1200)), (5, 5));
    }
}
#[test]
fn stats_settings_record_round_trips_and_rejects_other_words() {
    let mut c = Config::default();
    assert_eq!(Config::read(c.record()), Some(c));
    // Every value of every row, from a different start each time.
    for edit in 1..=6 {
        for _ in 0..9 {
            c.step(edit, true);
            c.night = !c.night;
            assert_eq!(Config::read(c.record()), Some(c));
            assert_eq!(Settings::decode(c.record()), None);
        }
    }
    let tag = Config::default().record() & 0xff00_0000;
    // A position past each list's end, an unused bit, and other records.
    for bad in [7, 5 << 3, 9 << 6, 6 << 10, 3 << 13, 1 << 18, 1 << 23] {
        assert_eq!(Config::read(tag | bad), None, "{bad:#x}");
    }
    use firmware_core::settings::{AfcFindings, FcpFindings, TimerMode};
    for other in [
        0,
        u32::MAX,
        Settings::default().encode(),
        TimerMode::record(TimerMode::Active),
        FcpFindings::record(None),
        AfcFindings::record(None),
    ] {
        assert_eq!(Config::read(other), None);
        assert!(!firmware_core::calibration::Found::default().read(tag | other >> 8));
    }
}
/// Limits as the page sets them: this many steps right on each row.
fn limits(steps: [usize; 3]) -> Limits {
    let mut limits = Limits::default();
    for (row, steps) in steps.into_iter().enumerate() {
        for _ in 0..steps {
            limits.step(row as u8 + 1, true);
        }
    }
    limits
}
#[test]
fn limits_record_round_trips_and_rejects_other_words() {
    let all = Limits::ROWS.map(|trace| Limits::choices(trace).len());
    for row in 0..3 {
        for step in 0..all[row] {
            let mut steps = [1; 3];
            steps[row] = step;
            let set = limits(steps);
            let trace = Limits::ROWS[row];
            let value = Limits::choices(trace)[step];
            assert_eq!(set.get(trace), Some(value).filter(|v| *v != 0));
            assert_eq!(Limits::read(set.record()), Some(set));
            assert_eq!(Config::read(set.record()), None);
            assert_eq!(Settings::decode(set.record()), None);
        }
        // A position past the end of its list.
        let bad = 0x4d00_0000 | (all[row] as u32) << (4 * row);
        assert_eq!(Limits::read(bad), None);
    }
    // A full turn comes back to no limit.
    assert_eq!(limits(all), Limits::default());
    assert!(!Limits::default().any() && limits([0, 0, 1]).any());
    for bad in [0x4d00_1000, 0x4d80_0000, 0, u32::MAX] {
        assert_eq!(Limits::read(bad), None);
    }
    assert_eq!(Limits::read(Config::default().record()), None);
}
#[test]
fn a_limit_warns_once_per_excess_and_keeps_its_highest_reading() {
    // 1 A.
    let cfg = Config {
        limits: limits([0, 2, 0]),
        ..Config::default()
    };
    let mut s = Session::default();
    let feed = |s: &mut Session, from: u64, to: u64, ma| {
        for t in (from..=to).step_by(100) {
            s.sample(t, Some(load(ma)), cfg, false);
        }
    };
    // Exactly at the limit is not over it. The very first reading counts.
    feed(&mut s, 100, 1000, 1000);
    assert!(!s.over() && s.warnings == 0 && s.warning(1000, true).is_none());
    feed(&mut s, 1100, 1200, 1050);
    feed(&mut s, 1300, 1300, 1080);
    let shown = Warning {
        trace: GraphTrace::Current,
        limit: 1000,
        peak: 1080,
    };
    assert!(s.over() && s.warnings == 1);
    assert_eq!(s.warning(1300, true), Some(shown));
    let over = |s: &Session| {
        let events = (0..s.count).filter_map(|i| s.event(i));
        events
            .filter(|e| e.kind == Kind::Over(GraphTrace::Current))
            .map(|e| (e.ms, e.before, e.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(over(&s), [(1300, 1000, 1080)]);
    // Hovering around the limit stays one warning.
    for t in 0..10 {
        feed(
            &mut s,
            1400 + t * 1000,
            2300 + t * 1000,
            990 + (t % 2) as u16 * 20,
        );
    }
    assert_eq!((s.warnings, over(&s).len()), (1, 1));
    // The last reading over the limit was at 11,300 ms.
    feed(&mut s, 11_400, 13_200, 500);
    assert!(s.over());
    feed(&mut s, 13_300, 16_200, 500);
    assert!(!s.over());
    // It stays 5 s more, but leaves pages that need the line 5 s after it began.
    assert_eq!(s.warning(16_299, true), Some(shown));
    assert_eq!(s.warning(16_300, true), None);
    assert_eq!(s.warning(6099, false), Some(shown));
    assert_eq!(s.warning(6100, false), None);
    // The next excess is a new one.
    feed(&mut s, 16_300, 16_300, 1010);
    assert_eq!(over(&s), [(16_300, 1000, 1010), (1300, 1000, 1080)]);
    assert_eq!(s.warnings, 2);
    // Gaps neither end nor repeat it.
    s.sample(16_400, None, cfg, false);
    feed(&mut s, 17_000, 17_000, 1010);
    assert_eq!(s.warnings, 2);
}
#[test]
fn each_quantity_has_its_own_limit_and_the_newest_shows() {
    // 5.3 V, 1 A and 100 W.
    let cfg = Config {
        limits: limits([1, 2, 10]),
        ..Config::default()
    };
    let mut s = Session::default();
    let at = |mv: u16, ma: u16| Sample {
        mv,
        ma,
        mw: u32::from(mv) * u32::from(ma) / 1000,
    };
    s.sample(100, Some(at(5400, 100)), cfg, false);
    assert_eq!(s.warning(100, true).unwrap().trace, GraphTrace::Voltage);
    s.sample(200, Some(at(5400, 1100)), cfg, false);
    assert_eq!(s.warning(200, true).unwrap().trace, GraphTrace::Current);
    // 110 W does not fit the event's 16 bits in mW.
    s.sample(300, Some(at(20_000, 5500)), cfg, false);
    let warning = s.warning(300, true).unwrap();
    assert_eq!((warning.trace, warning.peak), (GraphTrace::Power, 110_000));
    let event = (0..s.count)
        .filter_map(|i| s.event(i))
        .find(|e| e.kind == Kind::Over(GraphTrace::Power))
        .unwrap();
    assert_eq!((event.before, event.value), (10_000, 11_000));
    assert_eq!(event.kind.trace(), GraphTrace::Power);
    assert_eq!(s.warnings, 3);
    // Without limits nothing warns.
    s = Session::default();
    s.sample(100, Some(at(28_000, 5000)), Config::default(), false);
    assert!(!s.over() && s.warning(100, true).is_none());
}
#[test]
fn a_stopped_sensor_stays_on_its_page_and_visits_the_others() {
    // At once, whenever it happened, then 3 s of every 10.
    for since in [0, 1, 7_300, 86_400_000] {
        for (after, visible) in [
            (0, true),
            (2_999, true),
            (3_000, false),
            (9_999, false),
            (10_000, true),
            (12_999, true),
            (13_000, false),
            (3_600_000, true),
        ] {
            assert!(lost_notice(since + after, since, true));
            assert_eq!(lost_notice(since + after, since, false), visible, "{after}");
        }
    }
}
#[test]
fn limits_apply_once_their_editor_closes() {
    let mut s = Session::default();
    let old = Config::default();
    s.sample(100, Some(load(2000)), old, false);
    // Passing 0.5 A on the way to 3 A.
    let editing = Config {
        limits: limits([0, 1, 0]),
        ..old
    };
    let config = s.in_use(editing, true);
    assert_eq!(config, old);
    s.sample(200, Some(load(2000)), config, false);
    assert_eq!(s.warnings, 0);
    s.sample(300, Some(load(2000)), s.in_use(editing, false), false);
    assert_eq!((s.warnings, s.over()), (1, true));
    // Raising the limit ends the warning at once.
    let raised = Config {
        limits: limits([0, 6, 0]),
        ..old
    };
    s.sample(400, Some(load(2000)), raised, false);
    assert!(!s.over() && s.warning(400, true).is_none());
}
#[test]
fn the_limits_page_edits_its_three_rows() {
    let mut n = Navigation::<false>::for_build(Page::Tabs(Tab::Stats), Settings::default());
    let mut press = |key| {
        let mut v = Input::default();
        for b in [key, 0] {
            for _ in 0..DEFAULT_THRESHOLD {
                let (input, cmd) = n.update(b);
                assert!(cmd.is_none());
                v = input;
            }
        }
        v
    };
    press(OK);
    let mut v = Input::default();
    for _ in 0..5 {
        v = press(RIGHT);
    }
    assert_eq!((v.lab.panel, v.editing()), (Panel::Limits, false));
    for (edit, trace) in (1..).zip(Limits::ROWS) {
        v = press(OK);
        assert_eq!((v.lab.edit, v.editing()), (edit, true));
        v = press(LEFT);
        let highest = Limits::choices(trace).last().copied();
        assert_eq!(v.settings.lab.limits.get(trace), highest);
    }
    let set = v.settings;
    v = press(OK);
    assert_eq!((v.lab.edit, v.editing(), v.settings), (0, false, set));
    // Only the limits changed.
    let expected = Config {
        limits: set.lab.limits,
        ..Config::default()
    };
    assert_eq!(set.lab, expected);
    press(OK);
    assert!(!press(BACK).editing());
    assert_eq!(press(RIGHT).lab.panel, Panel::Extremes);
}
#[test]
fn stats_settings_are_saved_once_their_editor_closes() {
    let mut n = Navigation::<false>::for_build(Page::Tabs(Tab::Stats), Settings::default());
    let mut press = |key| {
        let mut v = Input::default();
        for b in [key, 0] {
            for _ in 0..DEFAULT_THRESHOLD {
                v = n.update(b).0;
            }
        }
        v
    };
    press(OK);
    for _ in 0..4 {
        assert!(!press(RIGHT).editing());
    }
    let mut v = press(OK);
    assert_eq!((v.lab.panel, v.lab.edit), (Panel::Settings, 1));
    v = press(RIGHT);
    assert!(v.editing());
    assert_eq!(v.settings.lab.end, 50);
    for _ in 0..5 {
        v = press(OK);
    }
    assert_eq!((v.lab.edit, v.editing()), (6, true));
    assert_eq!(press(LEFT).settings.lab.dim_to, 5);
    v = press(OK);
    assert_eq!((v.lab.edit, v.editing()), (0, false));
    // The level is skipped while dimming is off.
    for _ in 0..5 {
        v = press(OK);
    }
    assert_eq!(v.lab.edit, 5);
    for _ in 0..3 {
        v = press(LEFT);
    }
    assert_eq!(v.settings.lab.dim, 0);
    assert_eq!(press(OK).lab.edit, 0);
    // BACK closes the editor too, and keeps the value.
    press(OK);
    v = press(BACK);
    assert_eq!(
        (v.lab.edit, v.editing(), v.settings.lab.end),
        (0, false, 50)
    );
}
#[test]
fn events_jump_freezes_auto_and_sends_no_pd_request() {
    let mut n = Navigation::<false>::for_build(Page::Tabs(Tab::Stats), Settings::default());
    n.event_target = Target {
        newest: 1,
        count: 1,
        event: 1,
        trace: GraphTrace::Current,
        point: Some(10),
    };
    let mut tap = |key| {
        let mut v = Input::default();
        for b in [key, 0] {
            for _ in 0..DEFAULT_THRESHOLD {
                let (input, cmd) = n.update(b);
                assert!(cmd.is_none());
                v = input;
            }
        }
        v
    };
    assert_eq!(tap(OK).lab.panel, Panel::Dips);
    assert_eq!(tap(RIGHT).lab.panel, Panel::Session);
    assert_eq!(tap(RIGHT).lab.panel, Panel::Energy);
    assert_eq!(tap(RIGHT).lab.panel, Panel::Events);
    assert_eq!(tap(OK).lab.edit, 1);
    let v = tap(OK);
    assert_eq!(v.page, Page::Open(Open::Graph(GraphFocus::CursorA)));
    assert_eq!(v.cursors.a, 10);
    assert_eq!(v.graph_trace, GraphTrace::Current);
    assert_eq!(v.graph_window, GraphWindow::Auto);
}

#[test]
fn event_stays_in_its_bin_at_every_resolution() {
    // At 28.95 s the next bucket is closer, but it contains no spike.
    let mut session = Session::default();
    let mut h = History::default();
    for ms in (50..=660_050).step_by(100) {
        let s = Some(load(if ms == 28_950 { 1200 } else { 100 }));
        session.sample(ms, s, Config::default(), false);
        h.sample(ms, s);
        if [30_050, 91_050, 660_050].contains(&ms) {
            assert_eq!(session.event(0).unwrap().ms, 28_950);
            let target = session.target(0, &h);
            assert_eq!(target.trace, GraphTrace::Current);
            let offset = usize::from(target.point.unwrap());
            let peak = h
                .recent(GraphWindow::Auto)
                .nth(GraphWindow::Auto.points() - 1 - offset)
                .flatten()
                .unwrap();
            assert_eq!(peak.ma, if ms == 30_050 { 1200 } else { 210 }, "{ms}");
        }
    }
}

#[test]
fn expired_partial_block_does_not_jump_to_a_neighbour() {
    let mut session = Session::default();
    let mut h = History::default();
    for ms in [50, 150, 28_850, 28_950, 30_050, 10_800_050, 10_801_050] {
        let s = Some(load(if ms == 28_950 { 1200 } else { 100 }));
        session.sample(ms, s, Config::default(), false);
        h.sample(ms, s);
        if ms == 10_800_050 {
            assert!(session.target(0, &h).point.is_some());
        }
    }
    // The rolling block ring has reused the block starting at zero.
    assert_eq!(session.target(0, &h).point, None);
}

#[test]
fn session_extremes_keep_first_times_and_population_voltage_stats() {
    let mut s = Session::default();
    let cfg = Config::default();
    assert!(s.voltage.report().is_none());
    s.sample(50, None, cfg, false);
    for (ms, mv, ma) in [
        (150, 4990, 500),
        (250, 5010, 250),
        (350, 5010, 250),
        (450, 4990, 500),
    ] {
        s.sample(
            ms,
            Some(Sample {
                mv,
                ma,
                mw: u32::from(mv) * u32::from(ma) / 1000,
            }),
            cfg,
            false,
        );
    }
    let [min, max] = s.extremes(GraphTrace::Power).unwrap();
    assert_eq!(
        (min.ms, min.value, max.ms, max.value),
        (250, 1252, 150, 2495)
    );
    assert_eq!(s.extremes(GraphTrace::Current).unwrap()[0].ms, 250);
    assert_eq!(s.extremes(GraphTrace::Voltage).unwrap()[1].ms, 250);
    assert_eq!(s.voltage.report(), Some((5000, 1000, Some(200))));
    let mut s = Session::default();
    s.sample(1, Some(Sample::default()), cfg, false);
    assert_eq!(s.voltage.report(), Some((0, 0, None)));
    let mut s = Session::default();
    for t in 0..10000 {
        s.sample(
            t * 100,
            Some(Sample {
                mv: 65534 + (t % 2) as u16,
                ..load(20)
            }),
            cfg,
            false,
        );
    }
    assert_eq!(s.voltage.report(), Some((65535, 50, Some(1))));
}

#[test]
fn interruption_requires_sustained_load_and_recovery_with_no_missing_samples() {
    for (gap, low_ms, expected) in [
        (false, 100, false),
        (false, 200, true),
        (false, 10000, true),
        (false, 10100, false),
        (true, 600, false),
    ] {
        let mut s = Session::default();
        feed(&mut s, 100, 1500, 650);
        feed(&mut s, 1600, 1500 + low_ms, 22);
        if gap {
            s.sample(1600 + low_ms, None, Config::default(), false);
        }
        feed(
            &mut s,
            1600 + low_ms + u64::from(gap) * 100,
            1900 + low_ms,
            650,
        );
        let interruption = (0..s.count)
            .filter_map(|i| s.event(i))
            .find(|e| e.kind == Kind::Interruption);
        assert_eq!(interruption.is_some(), expected);
        if let Some(e) = interruption {
            assert_eq!((e.ms, e.before, e.value), (1600, low_ms as u16, 22));
        }
    }
    let mut s = Session::default();
    feed(&mut s, 100, 1600, 0);
    feed(&mut s, 1700, 2200, 400);
    assert_eq!(s.count, 1);
    assert_eq!(s.event(0).unwrap().kind, Kind::Peak);
}

#[test]
fn interval_uses_frozen_power_and_omits_empty_bins_in_both_directions() {
    let mut h = History::default();
    for t in (0..=10_000).step_by(200) {
        h.sample(t, (t != 400).then_some(load(1000)));
    }
    let mut f = Frozen::default();
    let mut pos = Cursors::default();
    pos.start();
    f.update(
        &h,
        GraphWindow::Detail10,
        GraphTrace::Power,
        Some(pos),
        10000,
    );
    assert_eq!(f.interval(pos).valid_ms, 0);
    h.sample(10200, Some(load(5000)));
    for (a, b) in [(49, 0), (0, 49)] {
        pos.a = a;
        pos.b = b;
        let result = f.interval(pos);
        assert_eq!(
            (result.span_ms, result.valid_ms, result.area),
            (9800, 9600, 48_000_000)
        );
    }
}

#[test]
fn interval_weights_partial_blocks_and_seconds_at_both_auto_seams() {
    let mut h = History::default();
    for t in (0..=3_600_400).step_by(200) {
        h.sample(
            t,
            Some(load(if t < 3_000_000 {
                2000
            } else if t < 3_540_000 {
                1000
            } else {
                500
            })),
        );
    }
    let mut f = Frozen::default();
    let mut pos = Cursors::default();
    pos.start();
    pos.history = Some(GraphWindow::Hour1);
    f.update(&h, GraphWindow::Auto, GraphTrace::Power, Some(pos), 3600400);
    pos.a = f.oldest();
    let out = f.interval(pos);
    assert_eq!(out.span_ms, 3600400);
    assert_eq!(out.valid_ms, out.span_ms);
    assert_eq!(
        out.area,
        3_000_000u64 * 10_000 + 540_000 * 5000 + 60_400 * 2500
    );
}

#[test]
fn night_changes_only_its_own_setting_and_stats_fire_no_commands() {
    let mut n = Navigation::<false>::for_build(Page::Tabs(Tab::Stats), Settings::default());
    let mut press = |key| {
        let mut v = Input::default();
        for b in [key, 0] {
            for _ in 0..DEFAULT_THRESHOLD {
                let (input, cmd) = n.update(b);
                assert!(cmd.is_none());
                v = input;
            }
        }
        v
    };
    assert_eq!(press(OK).lab.panel, Panel::Dips);
    assert_eq!(press(LEFT).lab.panel, Panel::Cable);
    assert_eq!(press(LEFT).lab.panel, Panel::Night);
    let v = press(OK);
    // Kept at once: there is no editor to close.
    assert!(v.settings.lab.night && !v.editing());
    assert_eq!(press(LEFT).lab.panel, Panel::Stability);
    assert_eq!(press(LEFT).lab.panel, Panel::Extremes);
    assert_eq!(press(OK).lab.quantity, GraphTrace::Voltage);
    assert_eq!(press(OK).lab.quantity, GraphTrace::Current);
    assert_eq!(press(OK).lab.quantity, GraphTrace::Power);
    let v = press(BACK);
    let mut expected = Settings::default();
    expected.lab.night = true;
    assert_eq!(v.settings, expected);
    assert_eq!(warm(0), 0);
    assert_eq!(warm(0xf800), 0xf800);
}

/// One meter loop: every fast reading, and the steady one when it is due.
struct Meter {
    dips: firmware_core::dips::Detector,
    steady: firmware_core::steady::Steady,
    session: Session,
}
impl Meter {
    fn new() -> Self {
        Self {
            dips: Default::default(),
            steady: Default::default(),
            session: Session::default(),
        }
    }
    /// Readings of `mv` and `ma`, one each 35 ms from `start` until `stop`.
    fn feed(&mut self, start: u64, stop: u64, reading: impl Fn(u64) -> (u16, u16)) {
        for t in (start..stop).step_by(35) {
            let (mv, ma) = reading(t);
            let sample = |mv: u16, ma: u16| Sample {
                mv,
                ma,
                mw: u32::from(mv) * u32::from(ma) / 1000,
            };
            self.dips.sample(t, Some(mv.into()));
            self.session
                .quick(t, Some(sample(mv, ma)), self.dips.active());
            if let Some((mv, ma)) = self.steady.add(t, (Some(mv), Some(ma))) {
                let number = sample(mv.unwrap(), ma.unwrap());
                self.session
                    .sample(t, Some(number), Config::default(), self.dips.active());
            }
        }
    }
}

// A dip of one fast reading ends before the next steady one, which hides it.
#[test]
fn a_single_fast_reading_records_its_dip_and_extremes() {
    let mut meter = Meter::new();
    meter.feed(35, 3500, |_| (5000, 500));
    for lost in [35, 70, 105] {
        // One reading at each phase of the steady pace.
        let at = 3500 + lost * 100;
        meter.feed(at - 35 * 60, at, |_| (5000, 500));
        meter.feed(at, at + 35, |_| (4000, 2500));
        meter.feed(at + 35, at + 35 * 60, |_| (5000, 500));
        let events: Vec<_> = (0..meter.session.count)
            .filter_map(|i| meter.session.event(i))
            .filter(|e| e.kind == Kind::Dip)
            .collect();
        assert_eq!(events.len() as u32, meter.dips.count);
        assert_eq!((events[0].ms, events[0].value), (at, 4000));
        assert_eq!(events[0].before, 5000);
    }
    assert_eq!(meter.dips.count, 3);
    let [min, _] = meter.session.extremes(GraphTrace::Voltage).unwrap();
    let [_, max] = meter.session.extremes(GraphTrace::Current).unwrap();
    assert_eq!((min.value, max.value), (4000, 2500));
}

// An idle phone's short pulses average below the threshold: reading them one by
// one must not hold back the notice or fill EVENTS with peaks.
#[test]
fn short_pulses_do_not_hold_back_the_end_of_charge() {
    let mut meter = Meter::new();
    meter.feed(35, 7000, |_| (5000, 500));
    assert!(meter.session.armed);
    let before = meter.session.count;
    // 60 mA in one reading of eight, over 10 mA.
    meter.feed(7000, 75_000, |t| {
        (5000, if t / 35 % 8 == 0 { 60 } else { 10 })
    });
    assert!(meter.session.done);
    assert_eq!(meter.session.event(0).unwrap().kind, Kind::Done);
    assert_eq!(meter.session.count, before + 1);
}
