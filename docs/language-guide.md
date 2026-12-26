# `cook` Language Guide

## Variables & Constants

```cook
lowkey count = 0          // mutable
count += 1

deadass PI = 3.14159      // immutable (cannot reassign)
lowkey name: str = "Kai"  // optional gradual type annotation
```

Destructuring works for lists and maps:
```cook
lowkey [first, second] = [10, 20]
deadass { host, port } = { host: "127.0.0.1", port: 8080 }
```

## Types & Literals

- **Numbers:** `42`, `1_000_000`, `0xFF`, `0b1010`, `3.14`, `1e10`
- **Booleans:** `nocap` (`true`), `cap` (`false`)
- **Null:** `ghost`
- **Strings:** `"interpolated ${expr}"`, `"""triple quoted"""`, `'raw literal ${no}'`
- **Lists:** `[1, 2, ...other]`
- **Maps:** `{ name: "chef", score: 100, ...defaults }`
- **Ranges:** `0..10` (exclusive), `0..=10` (inclusive)

## Functions & Closures

```cook
cook add(a, b = 0) {
    yeet a + b
}

cook sum(...nums) {
    yeet nums.reduce((acc, n) => acc + n, 0)
}

deadass double = x => x * 2
deadass triple = cook(x) => x * 3
```

Closures capture mutable upvalues cleanly:
```cook
cook counter() {
    lowkey n = 0
    yeet cook() {
        n += 1
        yeet n
    }
}
```

## Control Flow

```cook
fr aura >= 100 {
    yap("HIM")
} nah fr aura > 0 {
    yap("mid")
} nah {
    yap("cooked")
}

// Ternary & nullish coalescing
lowkey label = aura > 50 ? "valid" : "L"
lowkey user = input ?? "anon"
```

## Pattern Matching (`clock`)

```cook
deadass status = clock code {
    era 200..=299 => "ate",
    era 404 => "ghosted",
    era 500 | 502 | 503 => "server cooked",
    era n fr n >= 400 => "client L: ${n}",
    whatever => "unknown vibe",
}
```

## Loops

```cook
spin i in 0..5 {
    fr i == 2 { skip }
    fr i == 4 { dip }
    yap(i)
}

spin idx, item in ["a", "b", "c"] {
    yap("${idx}: ${item}")
}

lowkey n = 3
grind n > 0 {
    yap(n)
    n -= 1
}
```

## Error Handling (`risk` / `flop` / `periodt` / `crashout`)

```cook
risk {
    fr bad {
        crashout "we're completely cooked"
    }
} flop (err) {
    yap("caught:", err)
} periodt {
    yap("always runs, periodt")
}
```

## Blueprints (Classes & Inheritance)

```cook
blueprint Animal(name) {
    cook speak() {
        yeet "${me.name} makes a sound"
    }
}

blueprint Dog(name, breed) : Animal {
    cook init(name, breed) {
        me.name = name
        me.breed = breed
    }
    cook speak() {
        yeet "${me.name} (${me.breed}) barks no cap"
    }
    static cook species() {
        yeet "Canis familiaris"
    }
}
```

## Pipelines & Optional Chaining

```cook
deadass total = [1, 2, 3, 4, 5, 6]
    |> filter(x => x % 2 == 0)
    |> map(x => x * 10)
    |> reduce((a, b) => a + b, 0)

deadass zip = user?.address?.zip ?? "00000"
```

## Modules (`yoink` / `drop`)

```cook
// math_utils.cook
drop cook square(x) {
    yeet x * x
}

// main.cook
yoink { square } from "./math_utils.cook"
yoink "json"
yoink "http" as web
```

## Concurrency (`chill` / `holup` / `spawn` / `channel`)

```cook
chill cook fetch_user(id) {
    yeet { id: id, aura: 900 }
}

deadass u = holup fetch_user(7)
deadass t = spawn(heavy_fn, 100000)
deadass res = holup t

deadass ch = channel()
ch.send("hello from channel")
yap(ch.recv())
```
