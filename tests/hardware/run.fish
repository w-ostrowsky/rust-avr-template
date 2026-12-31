#!/usr/bin/env -S fish --no-config

# Checks the drivers, the boards and the main loop in the simulator, with the
# application in this folder instead of the real one. Needs simavr.
#
# Usage: tests/hardware/run.fish                       all boards
#        tests/hardware/run.fish <board> [no-sleep|no-analog]

cd (status dirname)/../..
or exit 1

set -l out target/hardware-test
mkdir -p $out
or exit 1

# Without a board: test all of them at the same time.
if not set -q argv[1]
    gcc -O2 -Wall tests/hardware/firmware.c -o $out/firmware -lsimavr -lelf -lm
    or exit 1

    set -l tests nano mega2560 trinket "nano no-sleep" "nano no-analog"
    for test in $tests
        tests/hardware/run.fish (string split ' ' $test) >"$out/$test.log" 2>&1 &
    end
    wait

    # `wait` does not return the exit status, so look for the result in the
    # logs. It is missing if the build failed or the simulator crashed.
    set -l failed 0
    for test in $tests
        cat "$out/$test.log"
        if not string match --quiet '  0 failed' <"$out/$test.log"
            echo "$test: FAILED"
            set failed 1
        end
    end
    exit $failed
end

set -l board $argv[1]
set -l name (string join - $argv)
set -l features (string join , hardware-test $argv)
set -l config
test -d boards/$board
and set config --config boards/$board/cargo.toml

cargo build --quiet --release --no-default-features --features $features $config \
    --target-dir $out/$name
or exit 1

set -l elf $out/$name/avr-none/release/demo.elf
avr-objcopy -O binary -R .eeprom $elf $out/$name.bin
or exit 1

# Only the end of the main loop may sleep.
set -l expected 1
contains no-sleep $argv
and set expected 0
set -l sleeps (avr-objdump -d $elf | string match --regex '\tsleep' | count)
if test $sleeps -ne $expected
    echo "$name: $sleeps SLEEP instructions instead of $expected"
    exit 1
end

# The analog results: `VALUES` in the `adc` module.
set -l address (avr-nm $elf | string match --regex --groups-only '^(\S+) .*3adc.*VALUES')
set -l static_end (avr-nm $elf | string match --regex --groups-only '^(\S+) . _end$')
$out/firmware $board $out/$name.bin "$address" "$static_end" $argv[2..]
