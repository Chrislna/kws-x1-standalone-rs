//! A message in progress hides the CC level (STATUS0 ACTIVITY), so the startup
//! measurement and the sniffer's orientation must read it in a gap.
use core::{
    pin::pin,
    task::{Context, Poll, Waker},
};
use embedded_hal_async::{
    delay::DelayNs,
    i2c::{ErrorKind, ErrorType, I2c, Operation},
};
use fusb302_pd::{
    pd_sniff,
    snapshot::snapshot,
    sniffer::{Error, Sniffer},
    startup::Diagnostic,
};

// DS Table 16.
const SWITCHES0: usize = 0x02;
const MEASURE: usize = 0x04;
const STATUS0: usize = 0x40;
const STATUS1: usize = 0x41;
// DS Table 37.
const BC_LVL: u8 = 0x03;
const ACTIVITY: u8 = 0x40;
const VBUSOK: u8 = 0x80;

/// Power-on values in `snapshot::REGISTERS` order, as on the board.
const BASELINE: [(usize, u8); 11] = [
    (0x01, 0x91),
    (SWITCHES0, 0x03),
    (0x03, 0x20),
    (0x06, 0x24),
    (0x07, 0x00),
    (0x08, 0x02),
    (0x09, 0x06),
    (0x0b, 0x01),
    (0x0a, 0x00),
    (0x0e, 0x00),
    (0x0f, 0x00),
];
const MDAC: u8 = 0x31;

/// A controller with the source's Rp on CC1, whose messages cover the first
/// `busy` reads of the level on each pin.
struct Chip {
    registers: [u8; 0x44],
    busy: usize,
    covered: usize,
}

impl Chip {
    fn new(switches0: u8, busy: usize) -> Self {
        let mut registers = [0; 0x44];
        for (register, value) in BASELINE {
            registers[register] = value;
        }
        registers[SWITCHES0] = switches0;
        registers[MEASURE] = MDAC;
        registers[STATUS1] = 0x28; // both FIFOs empty
        Self {
            registers,
            busy,
            covered: 0,
        }
    }

    fn baseline(&self) -> [u8; 11] {
        BASELINE.map(|(register, _)| self.registers[register])
    }

    fn read(&mut self, register: usize) -> u8 {
        if register != STATUS0 {
            return self.registers[register];
        }
        if self.covered > 0 {
            self.covered -= 1;
            return VBUSOK | ACTIVITY; // the level reads low during a message
        }
        let on_cc1 = self.registers[SWITCHES0] & 0x04 != 0;
        VBUSOK | if on_cc1 { BC_LVL } else { 0 }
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
        match operations {
            [Operation::Write(pointer), Operation::Read(out)] => {
                for (offset, byte) in out.iter_mut().enumerate() {
                    *byte = self.read(usize::from(pointer[0]) + offset);
                }
            }
            [Operation::Write([register, value])] => {
                let register = usize::from(*register);
                // CONTROL1 RX_FLUSH clears itself (DS Table 23).
                self.registers[register] = match register {
                    0x07 => value & !0x04,
                    _ => *value,
                };
                if register == SWITCHES0 {
                    self.covered = self.busy;
                }
            }
            _ => panic!("unexpected transaction"),
        }
        Ok(())
    }
}

/// Counts the time asked for; nothing here waits.
#[derive(Default)]
struct Clock(u64);

impl DelayNs for Clock {
    async fn delay_ns(&mut self, ns: u32) {
        self.0 += u64::from(ns);
    }
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let Poll::Ready(output) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("scripted reads complete immediately")
    };
    output
}

fn measure(busy: usize) -> ([u8; 2], u64) {
    let mut chip = Chip::new(0x03, busy);
    let mut clock = Clock::default();
    let before = ready(snapshot(&mut chip)).expect("snapshot");
    let diagnostic = Diagnostic::once(chip.baseline(), MDAC);
    let report = ready(diagnostic.run(&mut chip, &mut clock, before)).expect("measurement");
    assert_eq!(report.listen, None);
    (report.status, clock.0 / 1_000_000)
}

#[test]
fn startup_reads_the_level_between_messages() {
    // A quiet line needs only the two 10 ms settling times.
    assert_eq!(measure(0), ([0x83, 0x80], 20));
    assert_eq!(measure(5), ([0x83, 0x80], 30));
    assert_eq!(measure(19), ([0x83, 0x80], 58));
}

#[test]
fn a_line_that_is_never_quiet_ends_the_wait_and_says_so() {
    assert_eq!(measure(usize::MAX), ([0xc0, 0xc0], 58));
}

#[test]
fn sniffer_finds_the_line_while_the_source_talks() {
    let start = |busy| {
        let mut chip = Chip::new(0x00, busy);
        let released = ready(snapshot(&mut chip)).expect("snapshot");
        let sniffer = Sniffer::once(chip.baseline(), MDAC);
        ready(sniffer.start(&mut chip, &mut Clock::default(), released, None))
            .map(|active| (active.selected(), active.cc_status()))
            .map_err(|failure| failure.error)
    };
    assert_eq!(start(0), Ok((1, [0x83, 0x80])));
    assert_eq!(start(5), Ok((1, [0x83, 0x80])));
    // Never guess a line from samples a message hides.
    assert_eq!(pd_sniff::orientation([0xc0; 2]), None);
    assert_eq!(start(usize::MAX), Err(Error::Orientation([0xc0; 2])));
}
