#!/bin/sh
# Writes every sample again. Run it from the Pulsar-Native folder:
#   sh plugins/vendor/orrery/samples/make.sh
set -e
here=plugins/vendor/orrery/samples
for name in halcyon real_sun twin_suns broken crowded outpost sol alpha_centauri; do
    cargo run -q -p orrery_core --example make_samples -- "$name" > "$here/$name.tmp"
    mv "$here/$name.tmp" "$here/$name.starsystem"
done
