// Runs the firmware of one board in simavr and checks its behaviour.
// The firmware is built with the application in app.rs. Started by run.fish.

#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <simavr/avr_adc.h>
#include <simavr/avr_eeprom.h>
#include <simavr/avr_ioport.h>
#include <simavr/avr_uart.h>
#include <simavr/sim_avr.h>

// Wiring and register addresses of a board.
typedef struct {
    const char *name, *mcu;
    uint32_t hz;
    char input_port;
    int power_button, blink_button;
    char led_port;
    int led;
    char pwm_port;
    int pwm;
    // Register and bits that connect the pin to the timer, their value for PWM,
    // and the register of the duty cycle.
    int pwm_mode_register, pwm_mode_mask, pwm_mode, pwm_duty_register;
    bool pwm_signal; // simavr cannot simulate the signal of every timer.
    int inputs, adc_channels[2]; // Of the inputs `level` and `limit`.
    bool uart;
    // Sleep mode register, and its value for power-down.
    int sleep_register, sleep_mask, power_down;
    int watchdog_register, adc_register;
    // Interrupt mask register and bit of the tick timer.
    int tick_register, tick_bit;
} board_t;

static const board_t BOARDS[] = {
    {"nano", "atmega328p", 16000000, 'D', 4, 5, 'B', 5, 'D', 3, 0xb0, 0x30, 0x20, 0xb4, true, 2, {0, 1}, true,
        0x53, 0x0f, 0x05, 0x60, 0x7a, 0x6f, 0x02},
    {"mega2560", "atmega2560", 16000000, 'B', 4, 5, 'B', 7, 'H', 3, 0xa0, 0xc0, 0x80, 0xa8, true, 2, {0, 1}, true,
        0x53, 0x0f, 0x05, 0x60, 0x7a, 0x6f, 0x02},
    {"trinket", "attiny85", 8000000, 'B', 0, 3, 'B', 1, 'B', 4, 0x4c, 0x30, 0x20, 0x4b, false, 1, {1}, false,
        0x55, 0x38, 0x30, 0x41, 0x26, 0x59, 0x10},
};

enum { MCUSR = 0x54 }; // The same on all chips.
enum { UCSR0A = 0xc0, UCSR0C = 0xc2, UBRR0L = 0xc4, UBRR0H = 0xc5 };

static const board_t *board;
static avr_t *avr;
static int analog_address;
static int static_end; // The first address after the static variables.
static int failures;

// Counters; tests reset them.
static int led_changes, sleeps, wakes, resets;
static avr_cycle_count_t awake_cycles, all_cycles;

// The PWM output.
static bool pwm_high;
static int pwm_pulses;
static avr_cycle_count_t pwm_changed_at, pwm_high_cycles;

// Bytes sent by the firmware.
static char sent[8192];
static int sent_count;
static avr_cycle_count_t first_sent_at, last_sent_at;
// Power-downs within 1 ms after the last byte, and those that cut it off.
static int close_power_downs, cut_off;

static void check(const char *what, bool ok)
{
    printf("  %-52s %s\n", what, ok ? "ok" : "FAIL");
    failures += !ok;
}

// --- State of the chip ---

static bool in_power_down_mode(void)
{
    return (avr->data[board->sleep_register] & board->sleep_mask) == board->power_down;
}

static bool is_powered_down(void)
{
    return avr->state == cpu_Sleeping && in_power_down_mode();
}

static bool watchdog_on(void) { return avr->data[board->watchdog_register] & 0x08; }
static bool adc_on(void) { return avr->data[board->adc_register] & 0x80; }

static bool led_on(void)
{
    avr_ioport_state_t state;
    avr_ioctl(avr, AVR_IOCTL_IOPORT_GETSTATE(board->led_port), &state);
    return state.port >> board->led & 1;
}

// A measured analog input, read from the firmware's memory.
static int analog(int input)
{
    int address = analog_address + 2 * input;
    return avr->data[address] | avr->data[address + 1] << 8;
}

static int level(void) { return analog(0); }
static int limit(void) { return analog(1); }

static double to_ms(avr_cycle_count_t cycles) { return 1000.0 * cycles / avr->frequency; }

// --- Running ---

static void run(double ms)
{
    static bool led, powered_down;
    avr_cycle_count_t left = ms * avr->frequency / 1000;

    while (left > 0) {
        int state = avr->state;
        avr_flashaddr_t pc = avr->pc;
        avr_cycle_count_t start = avr->cycle;

        // simavr keeps the timers running in power-down, a real chip does not.
        bool frozen = is_powered_down();
        if (frozen)
            avr->data[board->tick_register] &= ~board->tick_bit;
        avr_run(avr);
        if (frozen)
            avr->data[board->tick_register] |= board->tick_bit;

        if (avr->state == cpu_Crashed || avr->state == cpu_Done) {
            check("CPU keeps running", false);
            exit(1);
        }

        // The cycle counter starts again from 0 after a reset.
        avr_cycle_count_t cycles = avr->cycle > start ? avr->cycle - start : 0;
        left -= cycles < left ? cycles : left;
        all_cycles += cycles;
        if (state != cpu_Sleeping)
            awake_cycles += cycles;
        if (state == cpu_Sleeping && avr->state != cpu_Sleeping)
            wakes++;
        if (state != cpu_Sleeping && avr->state == cpu_Sleeping)
            sleeps++;
        if (avr->pc == 0 && pc != 0)
            resets++;
        if (led_on() != led) {
            led = !led;
            led_changes++;
        }

        // simavr also keeps sending in power-down, a real chip does not.
        if (is_powered_down() && !powered_down && sent_count > 0) {
            double since_last = to_ms(avr->cycle - last_sent_at);
            close_power_downs += since_last < 1;
            cut_off += since_last < 0.17; // One byte at 57600 baud.
        }
        powered_down = is_powered_down();
    }
}

static void set_pin(int pin, bool high)
{
    static int mask, value;
    mask |= 1 << pin;
    value = high ? value | 1 << pin : value & ~(1 << pin);

    // Keep the level when the firmware changes the pull-up.
    avr_ioport_external_t external = {.name = board->input_port, .mask = mask, .value = value};
    avr_ioctl(avr, AVR_IOCTL_IOPORT_SET_EXTERNAL(board->input_port), &external);

    // This can wake the CPU at once, outside run().
    int state = avr->state;
    avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_IOPORT_GETIRQ(board->input_port), pin), high);
    if (state == cpu_Sleeping && avr->state != cpu_Sleeping)
        wakes++;
}

// Buttons are active low.
static void hold(int button) { set_pin(button, false); }
static void release(int button) { set_pin(button, true); }

// Press and release a button with contact bounce.
static void press(int button)
{
    for (int i = 0; i < 3; i++) {
        hold(button);
        run(2);
        release(button);
        run(2);
    }
    hold(button);
    run(100);
    for (int i = 0; i < 3; i++) {
        release(button);
        run(2);
        hold(button);
        run(2);
    }
    release(button);
    run(100);
}

static void set_voltage(int input, int millivolts)
{
    int channel = board->adc_channels[input];
    avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_ADC_GETIRQ, channel), millivolts);
}

static void on_pwm(struct avr_irq_t *irq, uint32_t value, void *param)
{
    bool high = value & 1;
    if (high == pwm_high)
        return;
    if (pwm_high)
        pwm_high_cycles += avr->cycle - pwm_changed_at;
    else
        pwm_pulses++;
    pwm_high = high;
    pwm_changed_at = avr->cycle;
}

static bool pwm_connected(void)
{
    return (avr->data[board->pwm_mode_register] & board->pwm_mode_mask) == board->pwm_mode;
}

// The duty cycle set by the firmware, from 0 to 255; -1 if the pin would not be
// low although PWM is off.
static int pwm_duty(void)
{
    if (pwm_connected())
        return avr->data[board->pwm_duty_register];

    // simavr also writes the signal to the port register, a real chip does not.
    if (board->pwm_signal)
        return 0;

    avr_ioport_state_t state;
    avr_ioctl(avr, AVR_IOCTL_IOPORT_GETSTATE(board->pwm_port), &state);
    bool output = state.ddr >> board->pwm & 1, high = state.port >> board->pwm & 1;
    return output && !high ? 0 : -1;
}

// Measure the signal on the PWM pin for 100 ms: the part of the time that it is
// high, from 0 to 1.
static double measure_pwm(void)
{
    pwm_pulses = pwm_high_cycles = 0;
    avr_cycle_count_t start = pwm_changed_at = avr->cycle;
    run(100);
    if (pwm_high)
        pwm_high_cycles += avr->cycle - pwm_changed_at;
    return (double)pwm_high_cycles / (avr->cycle - start);
}

static void on_sent(struct avr_irq_t *irq, uint32_t value, void *param)
{
    if (sent_count == sizeof sent - 1)
        return;
    if (sent_count == 0)
        first_sent_at = avr->cycle;
    last_sent_at = avr->cycle;
    sent[sent_count++] = value;
    sent[sent_count] = 0;
}

static void forget_sent(void) { sent[sent_count = 0] = 0; }

static void send_command(char command)
{
    avr_raise_irq(avr_io_getirq(avr, AVR_IOCTL_UART_GETIRQ('0'), UART_IRQ_INPUT), command);
}

static int occurrences(const char *text)
{
    int count = 0;
    for (const char *p = sent; (p = strstr(p, text)); p++)
        count++;
    return count;
}

// --- Tests ---

static void test_running(void)
{
    led_changes = 0;
    run(1500);
    check("LED blinks", led_changes == 1);
    check("watchdog and ADC on, idle sleep", watchdog_on() && adc_on() && !in_power_down_mode());

    awake_cycles = all_cycles = wakes = 0;
    run(1000);
    printf("    awake %.2f %% of the time, %d wakes per second\n",
           100.0 * awake_cycles / all_cycles, wakes);
    // 100 ticks per second, and each one measures the analog inputs.
    check("sleeps between interrupts",
          awake_cycles * 50 < all_cycles && wakes <= 105 * (1 + board->inputs));
}

static void test_adc(void)
{
    check("ADC measures 2.5 V of 5 V", abs(level() - 512) <= 1);
    if (board->inputs == 1)
        return;

    check("ADC measures 3.5 V of 5 V", abs(limit() - 716) <= 1);
    set_voltage(0, 1000);
    run(25);
    check("ADC follows the first input only",
        abs(level() - 204) <= 1 && abs(limit() - 716) <= 1);
    set_voltage(1, 2000);
    run(25);
    check("ADC follows the second input only",
        abs(level() - 204) <= 1 && abs(limit() - 409) <= 1);
}

// The duty cycle of the PWM output follows the first analog input.
static void test_pwm(void)
{
    bool settings = true, signal = true;
    for (int millivolts = 250; millivolts < 5000; millivolts += 250) {
        set_voltage(0, millivolts);
        run(25);
        settings &= abs(pwm_duty() - 255 * millivolts / 5000) <= 1;
        if (board->pwm_signal)
            signal &= fabs(measure_pwm() - millivolts / 5000.0) < 0.01;
    }
    check("PWM duty cycle follows the input", settings);
    if (board->pwm_signal) {
        printf("    PWM frequency %d Hz\n", pwm_pulses * 10);
        check("PWM signal on the pin, about 977 Hz",
            signal && pwm_pulses >= 97 && pwm_pulses <= 99);
    }

    // Always high according to the datasheet; simavr shows it as always low.
    set_voltage(0, 5000);
    run(25);
    check("PWM: full duty", pwm_duty() == 255);
    // A duty cycle of 0 set in the timer would still give short pulses.
    set_voltage(0, 0);
    run(25);
    measure_pwm();
    check("PWM: zero duty has no pulses", pwm_duty() == 0 && !pwm_connected() && pwm_pulses == 0);

    // The timer stops in power-down, so the pin must not depend on it.
    set_voltage(0, 3000);
    bool ok = true;
    for (int i = 0; i < 20; i++) {
        run(25 + 0.13 * i);
        ok &= abs(pwm_duty() - 153) <= 1;
        press(board->power_button);
        ok &= is_powered_down() && pwm_duty() == 0 && !pwm_connected();
        press(board->power_button);
    }
    check("PWM: off in power-down, back after it", ok);
    set_voltage(0, 1000);
    run(25);
}

static void test_uart(void)
{
    static const char STATUS[] = "powered: true, blinking: true, level: 204, limit: 409\r\n";

    forget_sent();
    send_command('s');
    run(20);
    check("status reply", strcmp(sent, STATUS) == 0);

    int ubrr = avr->data[UBRR0L] | avr->data[UBRR0H] << 8;
    double baud = avr->frequency / (avr->data[UCSR0A] & 2 ? 8.0 : 16.0) / (ubrr + 1);
    check("57600 baud within 2 %, 8N1",
          fabs(baud - 57600) < 0.02 * 57600 && avr->data[UCSR0C] == 0x06);
    // simavr takes 11 instead of 10 bit times per byte.
    double bits = to_ms(last_sent_at - first_sent_at) / 1000 / (sent_count - 1) * baud;
    check("sends without gaps", bits > 10.9 && bits < 11.1);

    forget_sent();
    for (int i = 0; i < 30; i++) {
        send_command('s');
        run(0.175);
    }
    run(400);
    check("answers a burst of 30 commands", occurrences(STATUS) == 30);

    // Each of these saves the settings.
    forget_sent();
    for (int i = 0; i < 11; i++) {
        send_command('b');
        run(0.175);
    }
    run(300);
    check("loses no commands while saving",
        occurrences("blinking: false") == 6 && occurrences("blinking: true") == 5);
    send_command('b');
    run(50);

    double slowest = 0;
    for (int i = 0; i < 20; i++) {
        run(1.3);
        forget_sent();
        avr_cycle_count_t start = avr->cycle;
        send_command('s');
        run(20);
        slowest = fmax(slowest, to_ms(first_sent_at - start));
    }
    check("answers at once, not at the next tick", slowest < 1.5);

    forget_sent();
    send_command('x');
    run(20);
    check("ignores unknown commands", sent_count == 0);
}

// Switch off with a reply on its way, at different moments.
static void test_uart_before_power_down(void)
{
    bool ok = true;
    close_power_downs = cut_off = 0;

    for (int i = 0; i < 133; i++) {
        double moment = 5.0 + i*0.3;
        forget_sent();
        hold(board->power_button);
        run(moment);
        if (!in_power_down_mode())
            send_command('s');
        run(150);
        release(board->power_button);
        run(100);

        ok &= is_powered_down();
        ok &= sent_count == 0 || (occurrences("\n") == 1 && sent[sent_count - 1] == '\n');
        press(board->power_button);
    }

    check("reply is complete before power-down", ok && cut_off == 0 && close_power_downs > 3);
}

static void test_power_button(void)
{
    press(board->power_button);
    check("off: LED off, power-down", !led_on() && is_powered_down());
    check("off: watchdog and ADC off", !watchdog_on() && !adc_on());

    wakes = 0;
    run(5000);
    check("off: stays asleep", wakes == 0 && is_powered_down());
    press(board->blink_button);
    check("off: polled button does not wake", wakes == 0);

    bool ok = true;
    for (int i = 0; i < 20; i++) {
        wakes = 0;
        hold(board->power_button);
        run(5 + 0.13 * i);
        release(board->power_button);
        run(100);
        ok &= wakes > 0 && is_powered_down() && !led_on();
    }
    check("off: a glitch wakes, but does not switch on", ok);

    // Hold the button at different moments within a tick.
    ok = true;
    for (int i = 0; i < 20; i++) {
        hold(board->power_button);
        run(100);
        release(board->power_button);
        run(100 + 0.7 * i);
        hold(board->power_button);
        run(29);
        ok &= !in_power_down_mode();
        release(board->power_button);
        run(100);
        // Now on; a press of 29 ms must not have switched it off.
        ok &= !in_power_down_mode();
        press(board->power_button);
        ok &= is_powered_down();
    }
    check("presses shorter than 30 ms are ignored", ok);

    set_voltage(0, 4000);
    press(board->power_button);
    check("on: watchdog and ADC on", watchdog_on() && adc_on() && !in_power_down_mode());
    check("on: ADC measures the new level", abs(level() - 819) <= 1);
    led_changes = 0;
    run(2500);
    check("on: LED blinks", led_changes >= 2);
}

static void test_blink_button(void)
{
    press(board->blink_button);
    run(1100);
    led_changes = 0;
    run(2500);
    check("blink button stops the blinking", led_changes == 0);

    // Two slots of sequence number, setting and checksum.
    uint8_t eeprom[6];
    avr_eeprom_desc_t desc = {.ee = eeprom, .offset = 0, .size = sizeof eeprom};
    avr_ioctl(avr, AVR_IOCTL_EEPROM_GET, &desc);
    int latest = (uint8_t)(eeprom[0] + 1) == eeprom[3] ? 3 : 0;
    check("setting is saved", eeprom[latest] != 0xff && eeprom[latest + 1] == 0);
}

// Stop the tick, so that the main loop hangs in its sleep.
static void test_watchdog(void)
{
    check("no unexpected resets", resets == 0);

    avr->data[board->tick_register] &= ~board->tick_bit;
    int ms = 0;
    for (; resets == 0 && ms < 3000; ms++)
        run(1);
    printf("    reset after %d ms\n", ms);
    check("watchdog resets after about 1 s", resets == 1 && ms > 900 && ms < 1200);

    // The LED starts on after a watchdog reset, and the saved setting is
    // "not blinking".
    run(50);
    check("restarts and reports the watchdog reset", led_on() && watchdog_on());
    led_changes = 0;
    run(2500);
    check("restarts with the saved setting", led_changes == 0 && abs(level() - 819) <= 1);
    check("does not reset again", resets == 1);
}

// Reset the chip with each of the reset flags.
static void test_reset_reason(void)
{
    static const struct {
        int flags;
        const char *reply;
    } REASONS[] = {
        {0x01, "reset: power-on\r\n"},
        {0x02, "reset: external\r\n"},
        {0x04, "reset: brown-out\r\n"},
        {0x08, "reset: watchdog\r\n"},
        {0x05, "reset: power-on\r\n"},
        {0x00, "reset: unknown\r\n"},
    };
    bool replies = true, led = true, cleared = true;

    for (size_t i = 0; i < sizeof REASONS / sizeof *REASONS; i++) {
        avr_reset(avr);
        avr->data[MCUSR] = REASONS[i].flags;
        run(50);
        // Otherwise the next reset would show this reason again.
        cleared &= avr->data[MCUSR] == 0;
        led &= led_on() == (REASONS[i].flags == 0x08);

        if (board->uart) {
            forget_sent();
            send_command('r');
            run(20);
            replies &= strcmp(sent, REASONS[i].reply) == 0;
        }
    }

    if (board->uart)
        check("shows the reset reason", replies);
    check("LED starts on only after a watchdog reset", led);
    check("clears the reset flags", cleared);
}

// Everything must also work without the SLEEP instruction.
static void test_no_sleep(void)
{
    led_changes = 0;
    run(2500);
    check("LED blinks", led_changes == 2);
    check("ADC measures 2.5 V of 5 V", abs(level() - 512) <= 1);

    forget_sent();
    for (int i = 0; i < 11; i++) {
        send_command('b');
        run(0.175);
    }
    run(300);
    check("answers commands while saving", occurrences("\n") == 11);
    send_command('b');
    run(50);

    press(board->power_button);
    check("off: LED, watchdog and ADC off", !led_on() && !watchdog_on() && !adc_on());
    led_changes = 0;
    run(5000);
    check("off: stays off", led_changes == 0 && !adc_on());
    press(board->power_button);
    run(2500);
    check("on: LED blinks", led_changes >= 2 && watchdog_on() && adc_on());

    check("never sleeps", sleeps == 0);
    check("no unexpected resets", resets == 0);
}

// An application without analog inputs must run with the ADC off.
static void test_no_analog(void)
{
    led_changes = wakes = 0;
    run(2500);
    check("LED blinks", led_changes == 2);
    check("ADC stays off", !adc_on());
    // One per tick and none by the ADC.
    check("only the tick wakes the CPU", wakes >= 245 && wakes <= 255);

    forget_sent();
    send_command('s');
    run(20);
    check("status reply",
        strcmp(sent, "powered: true, blinking: true, level: 0, limit: 0\r\n") == 0);

    press(board->power_button);
    check("off: LED off, power-down", !led_on() && is_powered_down());
    press(board->power_button);
    led_changes = 0;
    run(2500);
    check("on: LED blinks, ADC stays off", led_changes >= 2 && !adc_on());
    check("no unexpected resets", resets == 0);
}

// --- Stack ---

enum { UNUSED = 0xa5 };

// Mark the RAM after the static variables, which only the stack uses.
static void mark_unused_ram(void)
{
    memset(avr->data + static_end, UNUSED, avr->ramend + 1 - static_end);
}

// Look how far the stack ever came down. The linker reserves a quarter of the
// RAM for it; see the README.
static void test_stack(void)
{
    int lowest = static_end;
    while (lowest <= avr->ramend && avr->data[lowest] == UNUSED)
        lowest++;

    int ram = avr->ramend - avr->ioend;
    int stack = avr->ramend + 1 - lowest;
    printf("    RAM: %d static + %d stack of %d bytes\n",
           static_end - avr->ioend - 1, stack, ram);
    check("stack fits its quarter of the RAM", stack > 0 && stack <= ram / 4);
}

// --- Setup ---

// Skip sleeping time instead of waiting for it.
static void do_not_wait(avr_t *avr, avr_cycle_count_t cycles) {}

// Limit how far simavr skips ahead at once.
static avr_cycle_count_t every_200_cycles(avr_t *avr, avr_cycle_count_t when, void *param)
{
    return when + 200;
}

int main(int argc, char **argv)
{
    static uint8_t flash[256 * 1024];

    const char *variant = argc == 6 ? argv[5] : "";
    bool no_sleep = strcmp(variant, "no-sleep") == 0;
    bool no_analog = strcmp(variant, "no-analog") == 0;
    if (argc != 5 && !no_sleep && !no_analog) {
        fprintf(stderr, "usage: %s <board> <flash image> <address of the analog values, hex> "
                "<end of the static variables, hex> [no-sleep|no-analog]\n",
                argv[0]);
        return 2;
    }
    for (size_t i = 0; i < sizeof BOARDS / sizeof *BOARDS; i++)
        if (strcmp(argv[1], BOARDS[i].name) == 0)
            board = &BOARDS[i];
    FILE *file = fopen(argv[2], "rb");
    analog_address = strtol(argv[3], NULL, 16) & 0xffff;
    static_end = strtol(argv[4], NULL, 16) & 0xffff;
    if (!board || !file || !static_end || (!analog_address && !no_analog)) {
        fprintf(stderr, "wrong board, flash image or address\n");
        return 2;
    }
    size_t size = fread(flash, 1, sizeof flash, file);
    fclose(file);

    avr = avr_make_mcu_by_name(board->mcu);
    if (!avr)
        return 2;
    avr_init(avr);
    avr->frequency = board->hz;
    avr->vcc = avr->avcc = avr->aref = 5000;
    avr->log = LOG_ERROR;
    avr->sleep = do_not_wait;
    avr_loadcode(avr, flash, size, 0);
    avr->codeend = avr->flashend;
    mark_unused_ram();
    avr_cycle_timer_register(avr, 200, every_200_cycles, NULL);

    release(board->power_button);
    release(board->blink_button);
    set_voltage(0, 2500);
    if (board->inputs == 2)
        set_voltage(1, 3500);
    avr_irq_register_notify(
        avr_io_getirq(avr, AVR_IOCTL_IOPORT_GETIRQ(board->pwm_port), board->pwm), on_pwm, NULL);
    if (board->uart) {
        uint32_t flags = 0;
        avr_ioctl(avr, AVR_IOCTL_UART_SET_FLAGS('0'), &flags);
        avr_irq_register_notify(
            avr_io_getirq(avr, AVR_IOCTL_UART_GETIRQ('0'), UART_IRQ_OUTPUT), on_sent, NULL);
    }

    printf("%s %s\n", board->name, variant);
    if (no_sleep) {
        test_no_sleep();
    } else if (no_analog) {
        test_no_analog();
    } else {
        test_running();
        test_adc();
        test_pwm();
        if (board->uart) {
            test_uart();
            test_uart_before_power_down();
        }
        test_power_button();
        test_blink_button();
        test_watchdog();
        test_reset_reason();
    }
    test_stack();

    printf("  %d failed\n", failures);
    return failures != 0;
}
