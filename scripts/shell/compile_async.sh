#!/bin/bash
# Compile bot on server in background
cd ~/pump-fun-sniper-bot
~/.cargo/bin/cargo build --release 2>&1 > /tmp/cargo_build_final.log
echo "Build completed at $(date)" >> /tmp/cargo_build_final.log
