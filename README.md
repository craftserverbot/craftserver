# CraftServer Discord bot

## Environment Setup

> **Note**
> Skip this section if you're using GitHub Codespaces.

First, make sure GitHub trusts your SSH key, some dependencies are private.

Install Rust, Git, and PostgreSQL. Then install `sqlx-cli`:

```sh
cargo install sqlx-cli --no-default-features --features native-tls,postgres
```

Add the database URL to `.env`:

```env
#                       username password hostname  database
DATABASE_URL=postgres://postgres:postgres@localhost/postgres
```

Now, run SQLX to create the database and run migrations:

```sh
sqlx database setup
# OR just run migrations
# sqlx migrate run
```

## Compiling

Make a file called `build.env` and add the build profile to it:

```env
BUILD_PROFILE=developer
```

Use `developer` for a single-server setup and `official` for multiple servers.

Now simply run `cargo build`.

### Cross-compiling, macOS to Linux

It's a bit more complicated here since the `ring` crate requires a C compiler.

```sh
rustup target add x86_64-unknown-linux-gnu

brew tap SergioBenitez/osxct
brew install x86_64-unknown-linux-gnu

export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-unknown-linux-gnu-gcc
export TARGET_CC=$(which x86_64-unknown-linux-gnu-gcc)

cargo build --target=x86_64-unknown-linux-gnu --release
```
