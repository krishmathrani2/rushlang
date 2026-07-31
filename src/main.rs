mod codegen;
mod errors;
mod lexer;
mod parser;
mod typecheck;
mod vm;

use errors::EcoError;
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};

const STARTING_MONEY: i64 = 800;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut dump: Option<String> = None;
    let mut file: Option<String> = None;
    for a in &args {
        match a.as_str() {
            "--dump-tokens" => dump = Some("tokens".to_string()),
            "--dump-ast" => dump = Some("ast".to_string()),
            "--dump-typed-ast" => dump = Some("typed-ast".to_string()),
            "--dump-bytecode" => dump = Some("bytecode".to_string()),
            other => file = Some(other.to_string()),
        }
    }

    match file {
        Some(path) => run_file(&path, dump.as_deref()),
        None => repl(),
    }
}

fn print_error(e: &EcoError) {
    eprintln!("{}", e);
}

fn run_file(path: &str, dump: Option<&str>) {
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: could not read `{}`: {}", path, e);
            std::process::exit(1);
        }
    };

    let tokens = match lexer::lex(&src) {
        Ok(t) => t,
        Err(e) => {
            print_error(&e);
            std::process::exit(1);
        }
    };
    if dump == Some("tokens") {
        for t in &tokens {
            println!("{:>4}:{:<3} {:?}", t.line, t.col, t.kind);
        }
        return;
    }

    let ast = match parser::parse(tokens) {
        Ok(a) => a,
        Err(e) => {
            print_error(&e);
            std::process::exit(1);
        }
    };
    if dump == Some("ast") {
        print!("{}", parser::ast::print_program(&ast));
        return;
    }

    let mut table = typecheck::SymbolTable::new();
    table.sync_known_money("money", STARTING_MONEY);
    let (typed, warnings) = match typecheck::check(&ast, &mut table) {
        Ok(r) => r,
        Err(e) => {
            print_error(&e);
            std::process::exit(1);
        }
    };
    for w in &warnings {
        eprintln!("{}", w);
    }
    if dump == Some("typed-ast") {
        let mut out = String::new();
        dump_typed_program(&typed, 0, &mut out);
        print!("{}", out);
        return;
    }

    let compiled = codegen::compile(&typed);
    if dump == Some("bytecode") {
        print!("{}", codegen::bytecode::dump(&compiled.code));
        return;
    }

    let mut vm = vm::Vm::new(STARTING_MONEY);
    match vm.run(&compiled) {
        Ok(output) => {
            for line in output {
                println!("{}", line);
            }
        }
        Err(e) => {
            print_error(&e);
            std::process::exit(1);
        }
    }
}

fn repl() {
    println!("rushlang — CS2 buy-phase minigame REPL. Type `exit` to quit.");
    let mut table = typecheck::SymbolTable::new();
    table.sync_known_money("money", STARTING_MONEY);
    let mut vm = vm::Vm::new(STARTING_MONEY);

    let stdin = io::stdin();
    loop {
        print!("[${}] > ", vm.economy.money);
        io::stdout().flush().ok();

        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "exit" || line == "quit" {
            break;
        }

        let tokens = match lexer::lex(line) {
            Ok(t) => t,
            Err(e) => {
                print_error(&e);
                continue;
            }
        };
        let ast = match parser::parse(tokens) {
            Ok(a) => a,
            Err(e) => {
                print_error(&e);
                continue;
            }
        };
        let (typed, warnings) = match typecheck::check(&ast, &mut table) {
            Ok(r) => r,
            Err(e) => {
                print_error(&e);
                continue;
            }
        };
        for w in &warnings {
            println!("{}", w);
        }
        let compiled = codegen::compile(&typed);
        match vm.run(&compiled) {
            Ok(output) => {
                for l in output {
                    println!("{}", l);
                }
            }
            Err(e) => {
                print_error(&e);
                continue;
            }
        }
        table.sync_known_money("money", vm.economy.money);
    }
    println!("final money: ${}", vm.economy.money);
}

fn indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn dump_typed_program(prog: &typecheck::TypedProgram, depth: usize, out: &mut String) {
    for s in prog {
        dump_typed_stmt(s, depth, out);
    }
}

fn dump_typed_stmt(s: &typecheck::TypedStmt, depth: usize, out: &mut String) {
    use typecheck::TypedStmt::*;
    indent(depth, out);
    match s {
        Let { name, ty, expr, .. } => {
            out.push_str(&format!("Let {}: {} =\n", name, ty));
            dump_typed_expr(expr, depth + 1, out);
        }
        FnDecl { name, params, ret, body, .. } => {
            let ps = params.iter().map(|(n, t)| format!("{}: {}", n, t)).collect::<Vec<_>>().join(", ");
            out.push_str(&format!("Fn {}({}) -> {}\n", name, ps, ret));
            for st in body {
                dump_typed_stmt(st, depth + 1, out);
            }
        }
        If { cond, then_block, else_block, .. } => {
            out.push_str("If\n");
            dump_typed_expr(cond, depth + 1, out);
            indent(depth, out);
            out.push_str("Then\n");
            for st in then_block {
                dump_typed_stmt(st, depth + 1, out);
            }
            if let Some(eb) = else_block {
                indent(depth, out);
                out.push_str("Else\n");
                for st in eb {
                    dump_typed_stmt(st, depth + 1, out);
                }
            }
        }
        While { cond, body, .. } => {
            out.push_str("While\n");
            dump_typed_expr(cond, depth + 1, out);
            indent(depth, out);
            out.push_str("Do\n");
            for st in body {
                dump_typed_stmt(st, depth + 1, out);
            }
        }
        ExprStmt(e, _) => {
            out.push_str("ExprStmt\n");
            dump_typed_expr(e, depth + 1, out);
        }
        Buy { weapon, cost, .. } => {
            out.push_str(&format!("Buy({}) cost=${}\n", weapon, cost));
        }
    }
}

fn dump_typed_expr(e: &typecheck::TypedExpr, depth: usize, out: &mut String) {
    use typecheck::TypedExpr::*;
    indent(depth, out);
    match e {
        Number(n, t, _) => out.push_str(&format!("Number({}) : {}\n", n, t)),
        Str(s, t, _) => out.push_str(&format!("Str({:?}) : {}\n", s, t)),
        Bool(b, t, _) => out.push_str(&format!("Bool({}) : {}\n", b, t)),
        Ident(name, t, _) => out.push_str(&format!("Ident({}) : {}\n", name, t)),
        Unary(op, e2, t, _) => {
            out.push_str(&format!("Unary({:?}) : {}\n", op, t));
            dump_typed_expr(e2, depth + 1, out);
        }
        Binary(l, op, r, t, _) => {
            out.push_str(&format!("Binary({}) : {}\n", op, t));
            dump_typed_expr(l, depth + 1, out);
            dump_typed_expr(r, depth + 1, out);
        }
        Call(name, args, t, _) => {
            out.push_str(&format!("Call({}) : {}\n", name, t));
            for a in args {
                dump_typed_expr(a, depth + 1, out);
            }
        }
    }
}
