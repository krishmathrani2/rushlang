# ecolang

A toy programming language + compiler pipeline, themed as a CS2 buy-phase
economy simulator. Source → lexer → parser → type checker (+ flow-sensitive
static analysis) → bytecode → stack-based VM. The VM doubles as an
interactive terminal minigame.

The headline feature: the type checker has a "unit system" for money.
`Money + Percent` is a compile error the same way mixing `Meters + Seconds`
would be in a real unit-checked language — and unaffordable `buy()` calls are
rejected *before* anything runs, including cases where affordability depends
on which branch of an `if` you're in.

Language: Rust. Target: a custom stack-based bytecode VM (no LLVM, no JIT).

## Build & run

```sh
cargo build
cargo run -- path/to/file.eco    # compile + run a file
cargo run                        # no file → interactive REPL
cargo test                       # runs the tests/{good,bad,golden} suite
```

## Project tour

```
src/
├── main.rs              CLI entry point + REPL loop
├── lexer/                hand-written scanner → Vec<Token>
├── parser/                recursive-descent + Pratt-parsed expressions → AST
├── typecheck/
│   ├── mod.rs             type checker: unit rules, concrete affordability checks
│   ├── types.rs           Type enum, the unit-rule table, weapon/armor/loss data
│   └── flow.rs            flow-sensitive analysis: interval tracking across branches
├── codegen/                AST → flat bytecode (Instr enum)
├── vm/
│   ├── mod.rs             stack-based bytecode interpreter
│   └── economy.rs         win-probability formula, round simulation
└── errors.rs              shared error type + line/col pretty-printing
```

Each stage has a `--dump-*` flag so it's independently inspectable:

```sh
cargo run -- --dump-tokens   tests/good/round1.eco   # lexer output
cargo run -- --dump-ast      tests/good/round1.eco   # parsed tree
cargo run -- --dump-typed-ast tests/good/round1.eco  # typed AST + inferred types
cargo run -- --dump-bytecode tests/good/round1.eco   # flat instruction list
```

### The two static-analysis passes

1. **Concrete checking** (`typecheck/mod.rs`) — for straight-line code, the
   checker tracks the wallet's exact known value and rejects a `buy()` the
   moment the numbers don't work:

   ```sh
   $ cargo run -- tests/bad/bad_buy.eco
   type error: cannot afford AWP ($4750) with $1550 (line 2, col 1)
   ```

2. **Flow-sensitive checking** (`typecheck/flow.rs`) — inside a function,
   exact values aren't always known, so the checker instead tracks an
   *interval* per `Money` variable (narrowed by `if` comparisons, merged back
   together at branch joins) and proves affordability on every branch
   independently — no full SMT solver, just interval arithmetic:

   ```sh
   $ cargo run -- tests/bad/buy_round_flow.eco
   static analysis error: cannot prove AK47 ($2700) is affordable on this branch — `money` may be as low as $0 (line 5, col 9)
   ```

Both run at compile time. Nothing executes until every buy in the program is
provably affordable.

### The REPL

`cargo run` with no file starts a persistent session: one symbol table and
one VM live for the whole session, so static checks in line *N* see the real
post-execution wallet balance from line *N-1*. That's what makes a live
rejection possible mid-session — type `buy(AWP)` with too little money and
the compiler stops you before the purchase (or the round) ever runs.

## Test suite

`tests/cli.rs` runs the fixtures under `tests/` as the actual spec:

- `tests/good/*.eco` — must compile and run cleanly.
- `tests/bad/*.eco` + `tests/bad/*.expected` — must fail to compile with
  *exactly* the expected stderr text. This is the static-analysis proof.
- `tests/golden/*.eco` + `tests/golden/*.stdout` — deterministic programs
  (no `play_round()`, since that's the one RNG-driven instruction) snapshot
  their stdout for regression safety while refactoring the VM.

## Explicit non-goals (v2 ideas, not built here)

Kept out of scope on purpose, per the original build spec, to keep the
language small enough that the type-checking story stays the point:

- An LLVM (or any real) backend — this targets a small custom bytecode VM.
- Multi-round match state (MR12/MR24, half switches, full match economy).
- Bot AI that adapts its buys to your economy.
- Multiplayer (two real buy menus facing off against each other).
- Currency/unit types beyond `Money`/`Percent` (e.g. a compound
  `MoneyPerRound` type).
- Generics, closures, or `struct` types in general — the spec listed
  `struct` as an optional stretch goal, and it was cut to keep the focus on
  the type-checking story (`Loadout` is a native VM-side Rust struct, not a
  user-definable one).
