Rust AVR template
=================

Rust firmware template for AVR boards. The hardware basics are in place; replace
the example application with your own (see below).

| Board              | Chip       | Build                  | Flash                | Power button | Blink button | LED | Dimmer (PWM) | Analog inputs | Serial port |
|--------------------|------------|------------------------|----------------------|--------------|--------------|-----|--------------|-------------|--------------|
| Arduino Nano       | ATmega328P | `cargo build --release` | `cargo run --release` | D4      | D5      | D13 | D3 | A0, A1 | USB |
| Arduino Mega 2560  | ATmega2560 | `cargo build-mega2560` | `cargo run-mega2560` | D10     | D11     | D13 | D6 | A0, A1 | USB |
| Adafruit Trinket   | ATtiny85   | `cargo build-trinket`  | `cargo run-trinket`  | D0      | D3      | D1  | D4 | D2 | none |

Every build creates a HEX file next to the ELF file, for example
`target/avr-none/release/demo.hex` for the Nano and
`target/mega2560/avr-none/release/demo.hex` for the Mega.

## Build Instructions
1. Install prerequisites as described in the [`avr-hal` README] (`avr-gcc`, `avr-libc`, `avrdude`, [`ravedude`]).
   Also install the `fish` shell, which runs the linker script.

2. Clone this repository with `git clone --recurse-submodules`. In an existing
   clone, run `git submodule update --init` to fetch `avr-hal`.

3. Run `cargo build` to build the firmware.

4. Run `cargo run` to flash the firmware to a connected board.  If `ravedude`
   fails to detect your board, check its documentation at
   <https://crates.io/crates/ravedude>.

5. On the Nano and the Mega, `ravedude` then opens the serial console (57600
   baud). Send `s` to show the state, `b` to switch blinking on or off, or
   `r` to show the reason of the last reset.

[`avr-hal` README]: https://github.com/Rahix/avr-hal#readme
[`ravedude`]: https://crates.io/crates/ravedude

## Manual

### Using the Device
The example application blinks the LED: 1 s on, 1 s off. The first analog input
sets the brightness of the dimmer, a second LED on a PWM pin.

| Action                          | Result |
|---------------------------------|--------|
| Press the power button          | Switches the device off or on. While off, it uses very little power and only this button works |
| Press the blink button          | Stops or starts the blinking. The choice is kept without power |
| Send `s` on the serial port     | Shows the state and the analog inputs |
| Send `b`                        | The same as the blink button |
| Send `r`                        | Shows the reason of the last reset |

Connect the buttons between the pin and GND; no resistors are needed. Connect a
10 kΩ potentiometer to the analog input, and the LEDs with a series resistor. If
the LED (not the dimmer)
is on right after the start, the watchdog restarted the device because the
firmware hung.

### Changing It for Your Project
Copy the repository, then change only `src/app/` and `src/wiring/`:

| To add                 | Change in `src/app/`                                              | Change in `src/wiring/` |
|------------------------|-------------------------------------------------------------------|-------------------------|
| An output              | `Outputs`, `State::outputs()`                                     | `Io`, `write_outputs()`, pin |
| An output with variable brightness, speed or power | `Outputs` with a `u8`, `State::outputs()` | `Io` with a `PwmOutput`, `write_outputs()`, pin |
| A button               | `PolledGroup`, a `DebouncedInput` in `App`, a handler in `State`  | `Io`, `read_inputs()`, pin |
| An input that wakes the device | `PinInterruptGroup`, an `ActivationFilter` in `App`, a handler in `State` | As for a button, and `INTERRUPT_INPUTS`, `active_interrupt_inputs()`, `enable_input_interrupts()` |
| An analog input        | `AnalogGroup`                                                     | `read_inputs()`, `ANALOG_CHANNELS`, `DIDR0` |
| A delay or a period    | A `Timeout` or an `Interval` in the state that needs it           | |
| A state                | `State`; the compiler shows what else must handle it              | |
| A setting              | `Settings`, and increase `Settings::VERSION`                      | |
| A serial command       | `Command`, `App::on_byte_received()`                              | |

Example: a relay on pin D6 of the Nano that is on while the device is on.

1. In `src/app/mod.rs`, add `pub relay: bool` to `Outputs`.
2. In `src/app/state.rs`, add `relay: true` to the outputs of `State::On`. In
   `State::Off`, all outputs are off already.
3. In `src/wiring/mod.rs`, add the pin to `Io`:
   ```rust
   pub relay: Pin<Output, Relay>,
   ```
   and set it in `write_outputs()`:
   ```rust
   if outputs.relay {
       self.relay.set_high();
   } else {
       self.relay.set_low();
   }
   ```
4. In `src/wiring/nano.rs`, import `PD6`, add `pub type Relay = PD6;`, and add
   `relay: pins.pd6.into_output()` in `configure_pins()`. Do the same for every
   other board that you use.
5. Run `cargo test-host`, then `cargo run --release`.

A pin cannot drive a relay coil directly: use a transistor and a flyback diode, or
a relay module.

## Code Structure
- `src/app/` is the application, and `src/wiring/` connects its inputs and
  outputs to pins, with one file per board.
- `src/lib.rs` and its modules, including the application, are
  hardware-independent.
- `src/boards/` holds what is specific to the chip and the clock of each board,
  and `Board`, which combines them with the drivers.
- `src/hardware/` holds the drivers for the chip's peripherals, shared by all
  boards.
- `src/main.rs` holds the main loop, which connects the application and the board.
- `boards/` holds the build and flash settings of every board except the Nano.

### Your Own Application
Replace `src/app/` and `src/wiring/`; nothing else depends on them. `main.rs`
uses these parts of the application: `Inputs`, `Outputs`, `Settings` with
`VERSION`, `to_bytes()` and `from_bytes()`, and `App` with `new()`,
`on_reset()`, `update()`, `on_byte_received()`, `settings()` and
`can_power_down()`.

`App` connects the parts of the application, which each have their own file in
`src/app/`. `state.rs` is a state machine: every state holds the parts that work
only in that state, and every event has a method that decides what it means in
the current state. The application uses the hardware only through the traits in
`src/io.rs`, so that it can be tested without it. Saving the settings, the
watchdog and sleeping are the same for every application and stay in `main.rs`.

### Tests
| Command | Checks |
|---|---|
| `cargo test-host` | The application and the other modules of the library, on your computer |
| `tests/hardware/run.fish` | The drivers, the boards and the main loop, for every board, in [simavr], which must be installed |
| `tests/git-hooks.fish` | The check before every commit, see below |

The hardware tests use their own application and wiring in `tests/hardware/`, so
they keep working when you change yours. On the Nano they also run without the
SLEEP instruction and without analog inputs. Test the application with unit tests
in `src/app/`.

To check for unformatted Rust code and whitespace at the end of lines before every
commit, run `git config core.hooksPath scripts/git-hooks` once in your clone.

[simavr]: https://github.com/buserror/simavr

Work test-first: a unit test for the application logic, a simulator check for
the hardware functions.

The firmware sleeps in one place, at the end of the main loop. Nothing else may
wait: start the work, let an interrupt handler call `wake_main_loop()` when it is
done, and continue in the next iteration.

### SimulIDE
SimulIDE 1.1 does not wake up the CPU from idle sleep, so the normal firmware
stops at the first sleep. Build a version that never sleeps with
`cargo build-simulide` and load
`target/simulide/avr-none/release/demo.hex`. Do not use it on real
hardware: it works, but wastes power.

## Hardware Functions
| Function        | Where                                  | Notes |
|-----------------|----------------------------------------|-------|
| GPIO            | `src/wiring/`, `src/input.rs`      | Active-low inputs with pull-ups, in two groups (see below) |
| Analog inputs   | `src/hardware/adc.rs`                     | All inputs measured once per tick, 10 bits, relative to the supply voltage |
| Serial port     | `src/hardware/uart.rs`                    | Only on chips with a USART (`uart` feature); sending and receiving use interrupts |
| Clock           | `src/time.rs`                          | 10 ms ticks from a hardware timer |
| Timers          | `src/time.rs`                          | `Timeout` (one-shot) and `Interval` (periodic) |
| PWM             | `src/hardware/pwm.rs`                     | 8 bits, made by a timer without the CPU (see below) |
| Watchdog        | `src/hardware/watchdog.rs`                | 1 s timeout, fed by the main loop |
| Sleep           | `src/hardware/sleep.rs`                   | Idle between interrupts, power-down while the device is off |
| Reset reason    | `src/reset.rs`, `src/hardware/reset.rs` | Passed to `App::on_reset()`. Some bootloaders clear the flags first; the reason is then `Unknown` |
| EEPROM          | `src/storage.rs`                       | Two slots with checksums; a power loss while saving keeps the previous settings. `Saver` writes only changes |
| Brown-out       | `src/hardware/brown_out.rs`               | Reads the level set by the fuses |

### Input Groups
|              | Polled                      | Interrupt |
|--------------|-----------------------------|-----------|
| Use for      | Buttons and contacts        | Waking the device while it is off, short pulses |
| Pins         | Any                         | Pins with a pin-change interrupt |
| Read         | On every tick (10 ms)       | On every change |
| Provides     | State                       | State and number of pulses |

Debouncing is chosen per input in `src/app/mod.rs`:

- Polled group: `DebouncedInput`
- Interrupt group: `ActivationFilter` with `Debounce::Ms(30)` for mechanical
  contacts, or `Debounce::Off` to count every pulse of a clean signal

While the device is off, the clock, the watchdog, the ADC and the serial port are
stopped and only the interrupt group can wake it. If the `WDTON` fuse is programmed, the watchdog
cannot be stopped and restarts the device.

The CPU frequency is `CPU_HZ` in the board file. It must match the board's
oscillator and fuses.

Brown-out detection can only be enabled with a programmer, not by the firmware.
Enable it in any product that saves settings: without it, the EEPROM can be
corrupted at power-down.

### Analog Inputs
The channels are `ANALOG_CHANNELS` in `src/wiring/<board>.rs`: 0 to 7 on the ATmegas (the
Mega's A8 to A15 are not supported), 0 to 3 on the ATtiny85. Signals should have
a source resistance of at most 10 kΩ. An unconnected input gives random
values.

### PWM
`PwmOutput::set()` sets the duty cycle from 0 (always low) to 255 (always high).
The frequency is 977 Hz on the ATmegas and 488 Hz on the ATtiny85; change it with
`PRESCALER` in `src/hardware/pwm.rs`.

Only some pins can do this, because each belongs to a timer:

| Board   | Timer  | Pins |
|---------|--------|------|
| Nano    | Timer2 | D3, D11 |
| Mega    | Timer4 | D6, D7, D8 |
| Trinket | Timer1 | D4 |

Other timers are in `simple_pwm` of `avr-hal`, but the one of the tick is not
available: Timer1 on the ATmegas and Timer0 on the ATtiny85. Using it for PWM as
well does not compile ("use of moved value"). `Board::init()` chooses the timer.

In power-down the timers stop. So when `can_power_down()` returns true, all PWM
outputs must be 0, as in the example.

### Serial Port
The baud rate is `BAUD` in `src/hardware/uart.rs`; `serial-baudrate` in
`Ravedude.toml` must match. Print with `ufmt::uwrite!`, which is much smaller
than Rust's own formatting. At most 64 bytes can be waiting to be sent; the rest
is lost. The main loop handles the next command after the last reply was sent.

A product without a serial port saves about 1.5 KiB of flash and 220 bytes
of RAM: remove `uart` from the board's feature in `Cargo.toml`.

### Memory
A stack that grows into the static variables corrupts them without any error.
Two checks prevent this:

- The build keeps a quarter of the RAM free for the stack, and fails with
  "section `.bss' is not within region `data'" or a similar message when the
  static variables are larger.
- The hardware tests measure the stack: up to 130 bytes on the ATmegas. They use
  their own application, so avoid recursion and large local arrays in yours.

A build also fails if the program is larger than the flash. `avr-size` shows
what an ELF file uses: flash is `text` + `data`, static RAM is `data` + `bss`.
Constant text also uses RAM, because it is copied there at startup.

### Settings
When you change the byte layout of `Settings`, increase `Settings::VERSION`.

## Not Yet Tested on Hardware
So far the firmware has only run in simulators (simavr and SimulIDE). Check these
on a real board, because the simulators cannot:

- power consumption while sleeping and while switched off
- whether 30 ms of debouncing is enough for the buttons used
- the brown-out level read from the fuses
- PWM at full duty and, on the Trinket, the PWM signal itself: the simulator tests
  only check the timer registers for these
- a restart by the watchdog: some old bootloaders do not disable the watchdog and
  then reset again and again

## Adding a Board
A board can be an off-the-shelf board or your own PCB. Its chip must be supported
by `atmega-hal` or `attiny-hal`, both part of `avr-hal`. Pins use the chip's
names, such as `pd4`.

1. Add a feature to `Cargo.toml` (including `uart` if the chip has a USART0) and an entry to `BOARDS` in `build.rs`, with the size of its RAM.
2. Add `src/boards/<board>.rs`, using an existing board as a template, and select
   it in `src/boards/mod.rs`. Also select its tick timer and PWM timer there, and the sleep
   register in `src/hardware/sleep.rs` if the chip is an ATtiny.
3. Add `src/wiring/<board>.rs` with the pins, and select it in
   `src/wiring/mod.rs`.
4. Add `boards/<board>/` with `cargo.toml` and `Ravedude.toml`.
5. Add the `build-<board>` and `run-<board>` aliases to `.cargo/config.toml`.
6. For the hardware tests, add the board to `run.fish`, `firmware.c` and `wiring/`
   in `tests/hardware/`.

## License
Licensed under either of

 - Apache License, Version 2.0
   ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
 - MIT license
   ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

## Contribution
Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.
