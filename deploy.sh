#!/bin/bash
set -e
read -p "Deploy to '$1'? [enter] "

echo "Building for x86_64-unknown-linux-gnu"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-unknown-linux-gnu-gcc
export TARGET_CC=$(which x86_64-unknown-linux-gnu-gcc)
cargo build --target=x86_64-unknown-linux-gnu --release

echo "Deploying to '$1'"
rsync -Pvz "target/x86_64-unknown-linux-gnu/release/craftserver" "root@$1:/var/craftserver/craftserver"

echo "Restarting CraftServer"
ssh -l root "$1" "systemctl restart craftserver"
