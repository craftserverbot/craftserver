# CraftServer Discord bot

## Compiling

You'll need Rustup and Git installed. Make a file called `build.env` and add the build profile to it:

```env
BUILD_PROFILE=developer
```

> **Note**
> Make sure GitHub trusts your SSH key, some dependencies are private.

Now simply run `cargo build`.

### Cross compiling, macOS to Linux

It's a bit more complicated here since the `ring` crate requires a C compiler.

```sh
rustup target add x86_64-unknown-linux-gnu

brew tap SergioBenitez/osxct
brew install x86_64-unknown-linux-gnu

export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-unknown-linux-gnu-gcc
export TARGET_CC=$(which x86_64-unknown-linux-gnu-gcc)

cargo build --target=x86_64-unknown-linux-gnu --release
```
