#!/usr/bin/env -S fish --no-config

# Linker for the firmware: links with avr-gcc, then converts the result to HEX.
#
# Cargo has no post-build step, but linking is the last step of a build. The
# HEX file is placed next to the final ELF file: target/.../<profile>/.

avr-gcc $argv
or exit $status

# Cargo sets CARGO_BIN_NAME only when it builds a binary.
set -q CARGO_BIN_NAME
or exit 0

# Find the output file in the linker arguments.
set -l index (contains --index -- -o $argv)
or exit 0
set -l elf $argv[(math $index + 1)]

# Up to and including the profile: target/.../avr-none/release
set -l dir (string match --regex '^.*/avr-none/[^/]+(?=/)' -- $elf)
or exit 0

avr-objcopy -O ihex -R .eeprom $elf $dir/$CARGO_BIN_NAME.hex
