//! Serial port on USART0, for chips that have one.
//!
//! Interrupts move the bytes between the hardware and two queues, so the main
//! loop does not wait for them.

use core::cell::{Cell, RefCell};
use core::convert::Infallible;

use avr_device::interrupt::Mutex;
use demo::queue::Queue;
use ufmt::uWrite;

use super::hal::pac::{usart0::RegisterBlock, USART0};
use super::sleep::wake_main_loop;
use crate::boards::selected::CPU_HZ;

/// Must match `serial-baudrate` in `Ravedude.toml`.
const BAUD: u32 = 57_600;
/// Received bytes are lost when more than this are waiting. They wait while
/// a reply is being sent.
const RECEIVE_QUEUE: usize = 32;
/// The longest text that can be sent at once. The rest is lost.
const SEND_QUEUE: usize = 64;

/// Value of UBRR in double-speed mode, rounded to the nearest.
const UBRR: u32 = (CPU_HZ + 4 * BAUD) / (8 * BAUD) - 1;
const _: () = {
    let actual = CPU_HZ / (8 * (UBRR + 1));
    assert!(UBRR < 1 << 12);
    assert!(
        actual.abs_diff(BAUD) * 50 <= BAUD,
        "the baud rate is more than 2 % off"
    );
};

static RECEIVED: Mutex<RefCell<Queue<RECEIVE_QUEUE>>> = Mutex::new(RefCell::new(Queue::new()));
static TO_SEND: Mutex<RefCell<Queue<SEND_QUEUE>>> = Mutex::new(RefCell::new(Queue::new()));
/// True from handing a byte to the hardware until the last bit was sent.
static SENDING: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

pub struct Uart {
    _usart: USART0,
}

impl Uart {
    /// Start the serial port: 8 data bits, no parity, 1 stop bit.
    pub fn new(usart: USART0) -> Self {
        usart.ucsr0a().write(|w| w.u2x0().set_bit());
        usart.ubrr0().write(|w| unsafe { w.bits(UBRR as u16) });
        usart
            .ucsr0c()
            .write(|w| w.umsel0().usart_async().ucsz0().chr8());
        usart.ucsr0b().write(|w| {
            w.rxen0().set_bit();
            w.txen0().set_bit();
            w.rxcie0().set_bit();
            w.txcie0().set_bit()
        });

        Self { _usart: usart }
    }

    /// Return the next received byte, if any.
    pub fn read(&mut self) -> Option<u8> {
        avr_device::interrupt::free(|cs| RECEIVED.borrow(cs).borrow_mut().pop())
    }

    /// Queue a byte for sending. It is dropped if the queue is full.
    pub fn write(&mut self, byte: u8) {
        avr_device::interrupt::free(|cs| {
            TO_SEND.borrow(cs).borrow_mut().push(byte);
            registers().ucsr0b().modify(|_, w| w.udrie0().set_bit());
        });
    }

    /// Returns true until everything has been sent. The main loop is woken up
    /// at the end.
    pub fn is_sending(&self) -> bool {
        avr_device::interrupt::free(|cs| {
            SENDING.borrow(cs).get() || !TO_SEND.borrow(cs).borrow().is_empty()
        })
    }
}

/// For `ufmt::uwrite!`.
impl uWrite for Uart {
    type Error = Infallible;

    fn write_str(&mut self, text: &str) -> Result<(), Infallible> {
        for byte in text.bytes() {
            self.write(byte);
        }
        Ok(())
    }
}

/// Handle a received byte. Call from the board's receive interrupt.
pub fn on_receive() {
    // The error flags belong to the byte in UDR0, so read them first.
    let framing_error = registers().ucsr0a().read().fe0().bit_is_set();
    let byte = registers().udr0().read().bits();

    if !framing_error {
        avr_device::interrupt::free(|cs| RECEIVED.borrow(cs).borrow_mut().push(byte));
        wake_main_loop();
    }
}

/// Send the next byte. Call from the board's data-register-empty interrupt.
/// It repeats while the register is empty, so it is disabled when there is
/// nothing left to send.
pub fn on_data_register_empty() {
    avr_device::interrupt::free(|cs| match TO_SEND.borrow(cs).borrow_mut().pop() {
        Some(byte) => {
            registers().udr0().write(|w| unsafe { w.bits(byte) });
            // A pending transmit-complete flag belongs to an earlier byte.
            // Flags are cleared by writing 1.
            registers().ucsr0a().modify(|_, w| w.txc0().set_bit());
            SENDING.borrow(cs).set(true);
        }
        None => {
            registers().ucsr0b().modify(|_, w| w.udrie0().clear_bit());
        }
    });
}

/// Handle the end of the last byte. Call from the board's transmit-complete
/// interrupt.
pub fn on_transmit_complete() {
    avr_device::interrupt::free(|cs| SENDING.borrow(cs).set(false));
    wake_main_loop();
}

/// `Uart` owns the peripheral. These registers are only changed with
/// interrupts disabled.
fn registers() -> &'static RegisterBlock {
    unsafe { &*USART0::ptr() }
}
