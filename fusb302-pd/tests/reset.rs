//! A session that ends with the controller uncertain resets it. Only a reset
//! whose every register reads back at the baseline leaves the bus usable.
use core::{
    pin::pin,
    task::{Context, Poll, Waker},
};
use embedded_hal_async::{
    delay::DelayNs,
    i2c::{ErrorKind, ErrorType, I2c, Operation},
};
use fusb302_pd::{
    config::Error,
    port::{Board, Inspection, overhear, overheard, restore as reset},
    snapshot::{Snapshot, snapshot},
    startup::Diagnostic,
};

/// The port reads the time with every status sample. Nothing here waits for it.
struct Stopped;

impl embassy_time_driver::Driver for Stopped {
    fn now(&self) -> u64 {
        0
    }

    fn schedule_wake(&self, _: u64, _: &Waker) {}
}

embassy_time_driver::time_driver_impl!(static CLOCK: Stopped = Stopped);

// DS Table 16.
const SWITCHES0: usize = 0x02;
const SWITCHES1: usize = 0x03;
const MEASURE: usize = 0x04;
const CONTROL3: usize = 0x09;
const POWER: usize = 0x0b;
const RESET: usize = 0x0c;
const INTERRUPT: usize = 0x42;
const STATUS0: usize = 0x40;
const STATUS1: usize = 0x41;

/// Power-on values in `snapshot::REGISTERS` order, as on the board.
const BASELINE: [(usize, u8); 11] = [
    (0x01, 0x91),
    (SWITCHES0, 0x03),
    (SWITCHES1, 0x20),
    (0x06, 0x24),
    (0x07, 0x00),
    (0x08, 0x02),
    (CONTROL3, 0x06),
    (POWER, 0x01),
    (0x0a, 0x00),
    (0x0e, 0x00),
    (0x0f, 0x00),
];
const MDAC: u8 = 0x31;

fn values() -> [u8; 11] {
    BASELINE.map(|(_, value)| value)
}

struct Chip {
    registers: [u8; 0x44],
    /// A register that keeps this value through writes and, if `survives`, the reset.
    stuck: Option<(usize, u8)>,
    survives: bool,
    /// Transfers left until the bus fails.
    transfers: usize,
    writes: Vec<(usize, u8)>,
    reads: Vec<usize>,
}

impl Chip {
    fn power_on() -> Self {
        let mut chip = Self {
            registers: [0; 0x44],
            stuck: None,
            survives: false,
            transfers: usize::MAX,
            writes: Vec::new(),
            reads: Vec::new(),
        };
        chip.load_defaults();
        chip
    }

    /// Left by a session: receiver and transmitter on, VCONN driven on CC2 and
    /// Rd off, automatic GoodCRC and retries, the MDAC moved.
    fn mid_session() -> Self {
        let mut chip = Self::power_on();
        chip.registers[SWITCHES0] = 0x24;
        chip.registers[SWITCHES1] = 0x25;
        chip.registers[MEASURE] = 0x26;
        chip.registers[0x07] = 0x20;
        chip.registers[CONTROL3] = 0x07;
        chip.registers[POWER] = 0x0f;
        chip
    }

    fn load_defaults(&mut self) {
        for (register, value) in BASELINE {
            self.registers[register] = value;
        }
        self.registers[MEASURE] = MDAC;
        self.registers[STATUS0] = 0x80;
        self.registers[STATUS1] = 0x28; // both FIFOs empty
        self.hold();
    }

    fn hold(&mut self) {
        if let Some((register, value)) = self.stuck {
            self.registers[register] = value;
        }
    }
}

impl ErrorType for Chip {
    type Error = ErrorKind;
}

impl I2c for Chip {
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        assert_eq!(address, 0x22); // DS Table 15, default variant.
        if self.transfers == 0 {
            return Err(ErrorKind::Bus);
        }
        self.transfers -= 1;
        match operations {
            [Operation::Write(pointer), Operation::Read(out)] => {
                for (offset, byte) in out.iter_mut().enumerate() {
                    let register = usize::from(pointer[0]) + offset;
                    self.reads.push(register);
                    *byte = self.registers[register];
                }
            }
            [Operation::Write([register, value])] => {
                let register = usize::from(*register);
                self.writes.push((register, *value));
                if register == RESET {
                    assert_eq!(*value, 0x01, "SW_RES, not PD_RESET");
                    if !self.survives {
                        self.stuck = None;
                    }
                    self.load_defaults();
                } else {
                    self.registers[register] = *value;
                    self.hold();
                }
            }
            _ => panic!("unexpected transaction"),
        }
        Ok(())
    }
}

struct NoDelay;

impl DelayNs for NoDelay {
    async fn delay_ns(&mut self, _ns: u32) {}
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let Poll::Ready(output) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("scripted transfers complete immediately")
    };
    output
}

fn restore(chip: &mut Chip) -> Result<Snapshot, Error<ErrorKind>> {
    let board = Board {
        baseline: values(),
        measure: MDAC,
        sink_tx_ok: 17,
        stale_sink_tx_ng: true,
        inspection: Inspection {
            pin: 1,
            switches0: 0x24,
            sink_tx_ok: 32,
        },
    };
    ready(reset(chip, &board))
}

#[test]
fn the_baseline_table_follows_the_snapshot_order() {
    let found = ready(snapshot(&mut Chip::power_on())).expect("snapshot");
    assert_eq!(found.values[..11], values());
}

#[test]
fn a_reset_brings_a_live_session_back_to_the_baseline_in_one_write() {
    let mut chip = Chip::mid_session();
    let after = restore(&mut chip).expect("verified");
    assert_eq!(after.values[..11], values());
    // Only the local command: no Hard Reset (CONTROL3), no register repaired.
    assert_eq!(chip.writes, [(RESET, 0x01)]);
    // Every configuration register was looked at, MEASURE too.
    for (register, _) in BASELINE {
        assert!(chip.reads.contains(&register), "{register:#x} not read");
    }
    assert!(chip.reads.contains(&MEASURE));
}

#[test]
fn any_register_that_does_not_return_fails_the_check() {
    let all = BASELINE.into_iter().chain([(MEASURE, MDAC)]);
    for (register, good) in all {
        let mut chip = Chip::mid_session();
        chip.stuck = Some((register, good ^ 0x40));
        chip.survives = true;
        chip.hold();
        assert_eq!(
            restore(&mut chip),
            Err(Error::Verify {
                register: register as u8,
                value: good ^ 0x40,
            })
        );
        assert_eq!(chip.writes, [(RESET, 0x01)], "no retry, no repair");
    }
}

#[test]
fn a_transfer_that_fails_is_reported_and_ends_it() {
    // The reset, the snapshot and MEASURE.
    let mut transfers = Chip::mid_session();
    restore(&mut transfers).expect("verified");
    let needed = usize::MAX - transfers.transfers;
    for transfers in 0..needed {
        let mut chip = Chip::mid_session();
        chip.transfers = transfers;
        let Err(Error::Bus { register, source }) = restore(&mut chip) else {
            panic!("transfer {transfers} failed unnoticed")
        };
        assert_eq!(source, ErrorKind::Bus);
        if transfers == 0 {
            assert_eq!(usize::from(register), RESET);
        }
        assert!(chip.writes.len() <= 1, "no second attempt");
    }
}

/// One way to `BUS LATCHED  NO I2C ERR` before: a register that does not take its
/// write at startup. After the reset the same controller measures again.
#[test]
fn a_startup_check_left_uncertain_recovers() {
    let mut chip = Chip::power_on();
    chip.stuck = Some((POWER, 0x01));
    let before = ready(snapshot(&mut chip)).expect("snapshot");
    let failure = ready(Diagnostic::once(values(), MDAC).run(&mut chip, &mut NoDelay, before))
        .expect_err("POWER does not change");
    assert!(failure.unverified);
    assert!(matches!(
        failure.error,
        Error::Verify { register: 0x0b, .. }
    ));

    let after = restore(&mut chip).expect("verified");
    ready(Diagnostic::once(values(), MDAC).run(&mut chip, &mut NoDelay, after))
        .expect("measures again");
}

/// After a reset the meter may still wait for a charger that starts over by itself.
/// It listens on the session's CC and answers nothing.
#[test]
fn a_charger_is_overheard_without_an_answer() {
    const I_CRC_CHK: u8 = 1 << 4;
    for (pin, switches0) in [(Some(1), 0x07), (Some(2), 0x0b), (None, 0x07)] {
        let mut chip = Chip::mid_session();
        restore(&mut chip).expect("verified");
        chip.writes.clear();
        ready(overhear(&mut chip, pin)).expect("listens");
        // Rd stays on both CCs. SWITCHES1 keeps automatic GoodCRC and both
        // transmitters off, and nothing goes into the FIFO.
        assert_eq!(chip.writes, [(SWITCHES0, switches0), (POWER, 0x0f)]);
        assert_eq!(chip.registers[SWITCHES1], 0x20);

        assert!(!ready(overheard(&mut chip)), "a quiet line");
        chip.registers[INTERRUPT] = !I_CRC_CHK;
        assert!(!ready(overheard(&mut chip)), "noise is no message");
        chip.registers[INTERRUPT] = I_CRC_CHK;
        assert!(ready(overheard(&mut chip)), "a valid message");
        chip.transfers = 0;
        assert!(!ready(overheard(&mut chip)), "a dead bus says nothing");
    }
}
