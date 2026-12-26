use cook::checker::check_program;
use cook::formatter::format_program;
use cook::lexer::tokenize;
use cook::parser::parse;
use cook::run_captured;
use cook::span::SourceFile;
use cook::stdlib::BUILTIN_GLOBALS;

#[test]
fn basics_vars_consts_and_interpolation() {
    let (_v, out) = run_captured(
        r#"
deadass who = "chat"
lowkey aura = 40 + 2
aura += 58
yap("yo ${who}, aura=${aura}, nested=${{ a: 7 }.a}")
yap('raw ${who}')
yap("escaped \${who}")
"#,
    )
    .expect("should run");
    assert_eq!(out, "yo chat, aura=100, nested=7\nraw ${who}\nescaped ${who}\n");
}

#[test]
fn functions_closures_upvalues_defaults_and_rest() {
    let (v, out) = run_captured(
        r#"
cook make_counter(start = 0) {
    lowkey n = start
    yeet cook(step = 1) {
        n += step
        yeet n
    }
}

deadass c = make_counter(10)
yap(c(), c(5), c())

cook sum_all(first, ...rest) {
    lowkey total = first
    spin x in rest {
        total += x
    }
    yeet total
}
bet(sum_all(1, 2, 3, 4, 5) == 15, "sum_all math broke")
yap(sum_all(1, 2, 3, 4, 5))
"#,
    )
    .expect("should run");
    assert_eq!(out, "11 16 17\n15\n");
    let _ = v;
}

#[test]
fn control_flow_loops_break_continue_and_aliases() {
    let (_v, out) = run_captured(
        r#"
lowkey acc = []
spin i in 0..8 {
    fr i == 2 { skip }
    fr i == 6 { dip }
    acc.push(i)
}
yap(acc.join(","))

lowkey x = nocap
fr aint cap and (1 is 1) and (2 isnt 3) {
    yap("aliases work")
}
"#,
    )
    .expect("should run");
    assert_eq!(out, "0,1,3,4,5\naliases work\n");
}

#[test]
fn pattern_matching_clock_with_ranges_or_and_guards() {
    let (_v, out) = run_captured(
        r#"
cook classify(code) {
    yeet clock code {
        era 200..=299 => "ate",
        era 404 => "ghosted",
        era 500 | 502 | 503 => "cooked",
        era n fr n >= 400 => "client L ${n}",
        whatever => "idk",
    }
}
yap(classify(201), classify(404), classify(502), classify(418), classify(100))
"#,
    )
    .expect("should run");
    assert_eq!(out, "ate ghosted cooked client L 418 idk\n");
}

#[test]
fn blueprints_inheritance_and_static_methods() {
    let (_v, out) = run_captured(
        r#"
blueprint Animal(name) {
    cook speak() {
        yeet "${me.name} vibing"
    }
}
blueprint Dog(name, breed) : Animal {
    cook init(name, breed) {
        me.name = name
        me.breed = breed
    }
    cook speak() {
        yeet "${me.name} (${me.breed}) barks"
    }
    static cook sound() {
        yeet "woof"
    }
}
deadass d = Dog("Rex", "Shiba")
yap(d.speak())
yap(Dog.sound())
"#,
    )
    .expect("should run");
    assert_eq!(out, "Rex (Shiba) barks\nwoof\n");
}

#[test]
fn risk_flop_periodt_and_cross_frame_unwinding() {
    let (_v, out) = run_captured(
        r#"
cook boom() {
    crashout "kitchen on fire"
}
risk {
    boom()
} flop (err) {
    yap("caught:", err)
} periodt {
    yap("cleaned up")
}
"#,
    )
    .expect("should run");
    assert!(out.contains("caught:"));
    assert!(out.contains("kitchen on fire"));
    assert!(out.contains("cleaned up\n"));
}

#[test]
fn pipe_optional_chaining_nullish_destructuring_and_spread() {
    let (_v, out) = run_captured(
        r#"
deadass base = [1, 2, 3]
deadass ext = [...base, 4, 5, 6]
deadass total = ext
    |> filter(x => x % 2 == 0)
    |> map(x => x * 10)
    |> reduce((a, b) => a + b, 0)

deadass user = { name: "Kai", meta: ghost }
deadass { name } = user
deadass [a, b] = [10, 20]
yap(total, name, user?.meta?.bio ?? "no bio", a + b)
"#,
    )
    .expect("should run");
    assert_eq!(out, "120 Kai no bio 30\n");
}

#[test]
fn stdlib_json_crypto_regex_math_collections() {
    let (_v, out) = run_captured(
        r#"
yoink "json"
yoink "crypto"
yoink "regex"
yoink "math"
yoink "collections"

deadass parsed = json.parse('{"a":1,"b":[2,3]}')
bet(parsed.a == 1)
bet(parsed.b[1] == 3)
bet(json.stringify({ ok: nocap }) == '{"ok":true}')

bet(crypto.sha256("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
bet(crypto.base64_decode(crypto.base64_encode("cook")) == "cook")
bet(len(crypto.uuid()) == 36)

bet(regex.is_match("^cook-\\d+$", "cook-2026"))
bet(regex.find_all("@\\w+", "yo @kai and @chef").join(",") == "@kai,@chef")

bet(math.clamp(150, 0, 100) == 100)
bet(collections.unique([1, 2, 1, 3, 2]).join(",") == "1,2,3")
yap("stdlib ate")
"#,
    )
    .expect("should run");
    assert_eq!(out, "stdlib ate\n");
}

#[test]
fn concurrency_spawn_chill_holup_and_channels() {
    let (_v, out) = run_captured(
        r#"
cook square_sum(n) {
    lowkey s = 0
    spin i in 1..=n {
        s += i * i
    }
    yeet s
}
chill cook async_hi(who) {
    yeet "hi ${who}"
}
deadass t = spawn(square_sum, 10)
deadass h = async_hi("cook")
deadass ch = channel()
ch.send("ping")
yap(holup t, holup h, ch.recv())
"#,
    )
    .expect("should run");
    assert_eq!(out, "385 hi cook ping\n");
}

#[test]
fn static_checker_and_formatter_roundtrip() {
    let bad = "lowkey score = 10\nyap(scroe)\n";
    let sf = SourceFile::new("bad.cook", bad);
    let toks = tokenize(&sf).expect("lex");
    let prog = parse(&sf, toks).expect("parse");
    let res = check_program(&sf, &prog, BUILTIN_GLOBALS);
    assert!(res.errors.iter().any(|e| e.code == "E201"));
    assert!(res.errors[0].hint.as_deref().unwrap_or("").contains("score"));

    let messy = "cook   add(a,b){yeet a+b}";
    let msf = SourceFile::new("messy.cook", messy);
    let mtoks = tokenize(&msf).expect("lex");
    let mprog = parse(&msf, mtoks).expect("parse");
    let fmt1 = format_program(&mprog);
    assert_eq!(fmt1, "cook add(a, b) {\n    yeet a + b\n}\n");
}

#[test]
fn http_loopback_server_and_client() {
    let server_thread = std::thread::spawn(|| {
        run_captured(
            r#"
yoink "http"
http.serve(18923, cook(req, res) {
    res.status(200).json({ ok: nocap, path: req.path, who: req.query.who ?? "anon" })
}, { host: "127.0.0.1", max_requests: 1 })
"#,
        )
        .map(|(_, out)| out)
    });

    // Give listener a brief moment to bind
    std::thread::sleep(std::time::Duration::from_millis(80));

    let (_v, out) = run_captured(
        r#"
yoink "http"
deadass resp = http.get("http://127.0.0.1:18923/vibe?who=chef")
bet(resp.status == 200)
deadass data = resp.json()
yap(data.ok, data.path, data.who)
"#,
    )
    .expect("http client should succeed");

    let _ = server_thread.join().expect("thread").expect("server should succeed");
    assert_eq!(out, "nocap /vibe chef\n");
}
