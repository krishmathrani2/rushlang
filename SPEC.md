#  — Build Spec

A toy programming language + compiler pipeline, themed as a CS2 buy-phase economy
simulator. Source → lexer → parser → type checker (+ static analysis) → bytecode
→ VM. The VM doubles as an interactive terminal minigame.

Language: Rust. Target: custom stack-based bytecode VM (no LLVM).

---

## 1. Project structure

```
ecolang/
├── Cargo.toml
├── src/
│   ├── main.rs              # CLI entry point, REPL loop
│   ├── lexer/
│   │   ├── mod.rs
│   │   └── token.rs
│   ├── parser/
│   │   ├── mod.rs
│   │   └── ast.rs
│   ├── typecheck/
│   │   ├── mod.rs
│   │   ├── types.rs          # Type enum, unit rule table
│   │   └── flow.rs           # flow-sensitive static analysis pass
│   ├── codegen/
│   │   ├── mod.rs
│   │   └── bytecode.rs       # instruction enum
│   ├── vm/
│   │   ├── mod.rs
│   │   └── economy.rs        # round simulation logic
│   └── errors.rs             # shared error types + pretty printing
├── tests/
│   ├── good/                 # programs that should compile + run
│   ├── bad/                  # programs that should fail, with expected error
│   └── golden/               # source -> expected stdout snapshot tests
└── README.md
```

Build one module at a time, top to bottom. Each has a `--dump-*` CLI flag so
every stage is independently demoable before the next stage exists.

---

## 2. Language spec (v1 scope — do not exceed this)

### Types
- `Money` — int-backed, capped 0–16000
- `Percent` — float 0.0–1.0, used for loss-bonus multipliers etc.
- `Weapon` — enum-like: Pistol / SMG / Rifle / AWP / Utility, each with a fixed cost
- `Armor` — bool-ish (none / kevlar / kevlar+helmet)
- `Team` — CT | T
- `Int`, `Bool`, `String` — plain, for round counters / flavor text

### Control flow
- `if / else`
- `while`
- `for` (optional, cut if short on time)

### Declarations
- `let x: Type = expr`
- `fn name(params) -> Type { ... }`
- `struct` — optional stretch (e.g. a `Loadout` struct)

### Statements specific to the theme
- `buy(Weapon)` — built-in function, deducts Money, type-checked against balance
- `buy_armor()`
- `play_round()` — triggers VM's random simulation instruction
- `loss_bonus(n)` — built-in, computes economy bonus from consecutive losses

Keep the grammar to this list. Anything else is scope creep — write it in the
README as a "v2 idea" instead of building it.

---

## 3. Grammar (EBNF, informal)

```
program     := statement*
statement   := let_stmt | fn_decl | if_stmt | while_stmt | expr_stmt | buy_stmt

let_stmt    := "let" IDENT (":" TYPE)? "=" expr ";"
fn_decl     := "fn" IDENT "(" params? ")" ("->" TYPE)? block
if_stmt     := "if" "(" expr ")" block ("else" block)?
while_stmt  := "while" "(" expr ")" block
expr_stmt   := expr ";"
buy_stmt    := "buy" "(" IDENT ")" ";"

block       := "{" statement* "}"
params      := IDENT ":" TYPE ("," IDENT ":" TYPE)*

expr        := equality
equality    := comparison (("==" | "!=") comparison)*
comparison  := term (("<" | ">" | "<=" | ">=") term)*
term        := factor (("+" | "-") factor)*
factor      := unary (("*" | "/") unary)*
unary       := ("-" | "!") unary | call
call        := primary ("(" args? ")")*
primary     := NUMBER | STRING | IDENT | "(" expr ")" | "true" | "false"
```

Use **Pratt parsing** for the expr chain instead of hand-nesting all those
levels — cleaner and it's the technique actually worth learning here.

---

## 4. Type rule table (the core "unit system")

This is a lookup table your type checker consults for every binary op.
Format: `(LeftType, Op, RightType) -> ResultType | ERROR`

| Left    | Op | Right   | Result  | Notes                                  |
|---------|----|---------|---------|-----------------------------------------|
| Money   | +  | Money   | Money   |                                          |
| Money   | -  | Money   | Money   | error (static) if result would be < 0   |
| Money   | *  | Percent | Money   | e.g. price * loss_bonus_multiplier      |
| Money   | /  | Money   | Float   | ratio, not money                        |
| Money   | +  | Percent | ERROR   | the whole point of the language         |
| Percent | +  | Percent | Percent |                                          |
| Money   | -  | Weapon  | Money   | shorthand for `buy()`; cost is deducted |
| Int     | +  | Int     | Int     |                                          |

Extend this table as you build — but every new rule should feel like a real
CS2 economy fact, not an arbitrary language feature.

### Buy-specific static checks (compile-time, not runtime)
- `buy(Weapon)` where `Weapon.cost > current Money` → **compile error**, not
  a runtime crash. This is the headline feature: it fails before simulation.
- `buy_armor()` when `Money < 650` → compile error.
- Buying a rifle when `Money < 2000` → **warning**, not error (bad buy, but legal).

---

## 5. Flow-sensitive static analysis pass (the "deep" part)

Separate from type checking. Walks the control-flow graph of a function and
checks, on **every possible branch**, whether a purchase is guaranteed
affordable given what's known about `Money` on that path.

```
fn buy_round(money: Money) {
    if (money > 4000) {
        buy(AWP);        // fine on this branch
    } else {
        buy(AK47);       // is money guaranteed >= 2700 here? check it.
    }
}
```

Implementation approach:
1. Build a simple CFG from the AST (if/else = branch, while = loop back-edge)
2. For each branch, track a "known constraints" set (e.g. `money > 4000`)
3. At each `buy()` call, check if the current constraint set guarantees
   sufficient funds. If not provably safe → compile error pointing at the
   exact branch + line.

This doesn't need to be a full SMT solver — simple interval/constraint
tracking per branch is enough to be legitimate and demoable.

---

## 6. Bytecode instruction set

```rust
enum Instr {
    PushInt(i64),
    PushMoney(i64),
    PushPercent(f64),
    Add, Sub, Mul, Div,
    Load(String),
    Store(String),
    JumpIfFalse(usize),
    Jump(usize),
    Call(String, usize),   // fn name, arg count
    Return,
    Buy(String),            // weapon/armor identifier
    SimulateRound,          // triggers the random round outcome
    Print,
    Halt,
}
```

`Buy` and `SimulateRound` are the only theme-specific instructions — everything
else is a standard toy-VM instruction set.

---

## 7. Round simulation (VM economy logic)

Lives in `vm/economy.rs`. Keep it to one clean formula, don't over-build:

```rust
fn win_probability(player: &Loadout, bot: &Loadout) -> f64 {
    let base = 0.5;
    let weapon_edge = player.weapon.weight() - bot.weapon.weight();
    let armor_edge = player.armor.weight() - bot.armor.weight();
    (base + weapon_edge * 0.15 + armor_edge * 0.05).clamp(0.05, 0.95)
}
```

`SimulateRound` instruction: compute `win_probability`, roll a random `f64`
against it, update `Money` via loss-bonus rules on defeat, push result to
the VM's output.

Loss bonus table (real CS2 values, reuse them for authenticity):
`$1400 → $1900 → $2400 → $2900 → $3400` for consecutive losses 1–5.

---

## 8. REPL / minigame loop

`main.rs`, once the pipeline exists end-to-end:

```
loop {
    print!("> ");
    let line = read_line();
    let tokens = lexer::lex(&line)?;
    let ast = parser::parse(tokens)?;
    typecheck::check(&ast, &mut symbol_table)?;   // catches bad buys here
    let bytecode = codegen::compile(&ast);
    vm.run(bytecode);                              // executes, prints state
}
```

On any error (lex/parse/type/flow), print it with line/col and **do not**
execute — this is the whole "compiler stops you before it runs" narrative.

---

## 9. Milestones (build in this order)

| # | Milestone | Demo flag | Done when... |
|---|-----------|-----------|---------------|
| M0 | Cargo skeleton, CLI reads a file | — | prints file contents |
| M1 | Lexer | `--dump-tokens` | tokenizes a full buy-phase program |
| M2 | Parser → AST | `--dump-ast` | parses if/else, buy(), fn decls |
| M3 | Type checker + unit rules | `--dump-typed-ast` | rejects Money+Percent |
| M4 | Flow-sensitive analysis | (part of M3 output) | rejects unaffordable branch buy |
| M5 | Codegen → bytecode | `--dump-bytecode` | flat instruction list printed |
| M6 | VM (arithmetic + control flow) | — | fibonacci/fizzbuzz-equivalent runs |
| M7 | Economy sim (`Buy`, `SimulateRound`) | — | round outcome + loss bonus works |
| M8 | REPL loop | interactive | full buy-phase minigame playable |
| M9 | Polish: errors, `tests/`, README | — | golden tests pass, README has a tour |

Each milestone should be a separate commit/PR. Don't move to the next until
the demo flag for the current one works cleanly.

---

## 10. Test suite as spec

- `tests/good/*.eco` — programs that must compile and run without error
- `tests/bad/*.eco` + `tests/bad/*.expected` — programs that must fail, with
  the exact expected error message. This is your static analysis proof.
- `tests/golden/*.eco` + `.stdout` — source → expected terminal output,
  snapshot-style. Use for regression safety while refactoring the VM.

---

## 11. Demo script (30–45 seconds, record this)

1. `cargo run -- --dump-tokens round1.eco` → tokens
2. `cargo run -- --dump-ast round1.eco` → tree
3. `cargo run -- --dump-typed-ast bad_buy.eco` → **compile error**:
   `cannot afford AWP ($4750) with $1550 — round 2, line 9`
4. Fix the line, rerun → compiles clean, `--dump-bytecode` shows instructions
5. `cargo run` (REPL mode) → play 2–3 rounds live, show loss bonus updating
   money, then trigger a real buy error live by typing `buy(AWP)` with low funds

That's the whole pitch: same file, five flags, ends with a playable terminal
game that a static analysis pass is actively protecting you inside of.

---

## 12. Explicit v2 / cut list (write these in README, don't build them)

- LLVM backend
- Multi-round full match state (MR12/MR24)
- Bot AI that adapts buys to your economy
- Multiplayer (two real buy menus facing off)
- Currency/units beyond `Money`/`Percent` (e.g. compound `MoneyPerRound`)
- Generics, closures, structs beyond one flat `Loadout`-like type
