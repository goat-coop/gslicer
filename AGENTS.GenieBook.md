# GenieBook — Authoritative Genie & Doctest Reference

> **Scope & Ground Truth:** Everything in this book is derived directly from the Vala/Genie compiler (`valagenietokentype.vala`, `valageniescanner.vala`, `valagenieparser.vala`, `valadoctest.vala`, `valadoctestextractor.vala`, and `valadoctestrunner.vala`). It documents every rule, desugaring behavior, parser restriction, and doctest convention that **cannot** be inferred from `.vapi` files alone.

---

## Table of Contents

1. [Lexical Rules, Indentation, & Preprocessor](#1-lexical-rules-indentation--preprocessor)
2. [File Structure, Namespaces, & `uses` (Including GIO)](#2-file-structure-namespaces--uses-including-gio)
3. [Declarations, Default Visibility, & Modifier Placement](#3-declarations-default-visibility--modifier-placement)
4. [Variables, Types, Nullability, & Ownership](#4-variables-types-nullability--ownership)
5. [First-Class `Gee` Integration & Generics (`of`)](#5-first-class-gee-integration--generics-of)
6. [Arrays, Initializer Lists, & Slicing](#6-arrays-initializer-lists--slicing)
7. [OOP: Classes, Interfaces, Structs, Enums, Exceptions, Properties, & Signals](#7-oop-classes-interfaces-structs-enums-exceptions-properties--signals)
8. [Methods, Delegates, Lambdas, & Contracts](#8-methods-delegates-lambdas--contracts)
9. [Control Flow, Operators, & `print` Quirks](#9-control-flow-operators--print-quirks)
10. [D-Bus & Async Programming in Genie](#10-d-bus--async-programming-in-genie)
11. [C Interop, Attributes, & `libpeas-2` Plugins](#11-c-interop-attributes--libpeas-2-plugins)
12. [Writing & Running Doctests in Genie (Flagship Guide)](#12-writing--running-doctests-in-genie-flagship-guide)
13. [Vala -> Genie Quick Translation & Top AI Pitfalls](#13-vala---genie-quick-translation--top-ai-pitfalls)

---

## 1. Lexical Rules, Indentation, & Preprocessor

### 1.1 Indentation (`[indent=N]`)
- **Default without directive is TABS (`\t`), NOT spaces.** In `Genie.Scanner`, `_indent_spaces` starts at `0`, which counts `\t` characters.
- To use spaces (standard in almost all Genie projects), the **very first non-comment token** in the file must be `[indent=4]` (or `[indent=2]`, etc.) on its own line:
  ```genie
  [indent=4]
  ```
- **Scanner rule:** `[indent=N]` must be followed immediately by a newline (`EOL`), before any `uses` or declarations. If spaces are used without `[indent=N]`, `count_tabs()` returns `0` for every line, producing `syntax error, expected a declaration after end of line` or `tab indentation is incorrect`.
- **Integer division:** With `[indent=4]`, the scanner computes `indent_level = space_count / 4`. Never mix tabs and spaces. Always indent strictly by multiples of `N` spaces.

### 1.2 Mandatory Trailing Newline at EOF
- Every `.gs` file **must** end with a trailing `\n` newline character.
- If the file ends on a non-empty indented line without `\n`, the scanner cannot flush the final `EOL` / `DEDENT` tokens cleanly and fails with:
  `syntax error, expected dedent but got end of file`.

### 1.3 Line Continuation (No Implicit Operator Continuation)
- Genie statements terminate at `EOL`. **Never** leave a binary operator (`+`, `&&`, `and`, `==`, etc.) dangling at the end of a bare line.
- **Automatic continuation** happens **only** inside open `(...)` parentheses or `{...}` braces (note: **NOT** `[...]` brackets!):
  ```genie
  // VALID: inside parentheses
  var msg = _tool_error(
      name,
      "PathMissing",
      "Path does not exist: " + path)
  ```
  - Note: if you wrap a call across lines, avoid dangling punctuation outside parens. Putting the closing `)` at the end of the last argument (or on an indented line inside the parens) works because `open_parens_count > 0`.
- **Explicit continuation:** A backslash `\` immediately followed by `\n` (with **zero** trailing spaces after `\`) continues the logical line:
  ```genie
  var total = first_value + \
      second_value
  ```

### 1.4 Comments vs. `#` Preprocessor Directives
- **Line comments:** `// comment`
- **Block comments:** `/* comment */`
- **Doc comments (used by `valadoc` and `valac --doctest`):** `/** ... */`
- **`#` IS NEVER A COMMENT IN GENIE OR VALA!**
  - At **column 1**, `#` starts a Vala/Genie **preprocessor directive**:
    - `#if EXPR`, `#elif EXPR`, `#else`, `#endif`
    - Preprocessor expressions support `!`, `==`, `!=`, `&&`, `||`, `( )`, `true`, `false`, and symbols defined via `-D SYMBOL`.
  - Anywhere else (e.g. `assert(true) # wrong`), `#` lexes as `TokenType.HASH` and causes a **syntax error**.
  - *(Exception inside doctests only: a `# ` prefix at the start of a doc-comment snippet line marks a **hidden setup line** stripped by `valac --doctest` before compiling — see Section 12.)*

### 1.5 Literals & Identifier Escaping
- **Escaping reserved words:** Prefix any Genie keyword with `@` to use it as an identifier (e.g., `@default`, `@in`, `@event`, `@params`). Note `@` is stripped from the identifier name.
- **Strings:**
  - Standard: `"hello\n"` (`\'`, `\"`, `\\`, `\0`, `\b`, `\f`, `\n`, `\r`, `\t`, `\v`, `\xHH`, `\uHHHH`).
  - Verbatim (raw multiline, no escapes): `"""line 1\nline 2"""`.
  - Template string (interpolated): `@"Hello $name, sum=$(a + b)"`. Use `$$` for a literal `$`.
  - Verbatim template string: `@"""raw $name $(a + b)"""`.
- **Characters:** `'a'` (single character only; multi-char literals are an error).
- **Numbers:** Decimal (`42`, `3.14`), hex (`0xFF`), octal (`0o755`), binary (`0b1010`), suffixes `l`/`L`, `ll`/`LL`, `u`/`U`, `ul`/`UL`, `ull`/`ULL`, `f`/`F`, `d`/`D`.
- **Regex literals:** `/pattern/ismx` (modifiers: `i`, `s`, `m`, `x`). Lexed as a regex **only** immediately after `=`, `,`, `-`, `&&`, `==`, `>=`, `>`, `++`, `<=`, `<`, `!=`, `!`, `||`, `{`, `(`, `+`, or `return`.

---

## 2. File Structure, Namespaces, & `uses` (Including GIO)

### 2.1 Strict Top-to-Bottom File Order
1. `[indent=4]` (if using spaces)
2. Header / license / file-level doc comments
3. `uses` directives
4. Declarations (`namespace`, `class`, `interface`, `struct`, `enum`, `exception`, `delegate`, `const`, `def`, fields)
5. Optional top-level `init` entry point (script / executable files)

### 2.2 `uses` Forms
```genie
uses GLib
uses GLib, Gee

// Or block form:
uses
    GLib
    Gee
    Gtk
```

### 2.3 Critical GIO Rule: NEVER Write `uses Gio`
- In the Vala toolchain's `gio-2.0.vapi`, GIO types (`File`, `FileInfo`, `FileEnumerator`, `FileType`, `FileQueryInfoFlags`, `Bus`, `BusType`, `DBusProxy`, `IOError`, `SimpleAction`, `Cancellable`) are nested inside **`namespace GLib`**, NOT a separate `Gio` namespace!
- **In `.gs` files:** write `uses GLib` and reference `File`, `Bus`, `IOError`, etc. **unqualified** (or `GLib.File`). Writing `uses Gio` fails with `The namespace name 'Gio' could not be found`.
- **In `.vapi` files (Vala syntax):** there is no `uses`, so you **must** qualify them as `GLib.File`, `GLib.Object`, `GLib.ActionMap`, etc.

### 2.4 Namespaces
- Indented block, can be dotted:
  ```genie
  namespace MyApp.Tools
      class Helper : Object
          def run()
              pass
  ```
- **Top-level functions/fields in a namespace** automatically become `static` in that namespace (`namespace Foo` -> `def add(a : int, b : int) : int` is `Foo.add`).

---

## 3. Declarations, Default Visibility, & Modifier Placement

This is one of the biggest sources of AI errors when translating from Vala.

### 3.1 Default Visibility Is Determined by Leading Underscore `_`
- **No leading `_`** -> **`public`** by default!
- **Starts with `_`** -> **`private`** by default!
- Applies to classes, structs, interfaces, enums, error domains, delegates, constants, fields, methods, properties, and signals.
- *Exception:* `init` entry points and creation methods (`construct`) default to `public` regardless.

### 3.2 `internal` Modifier Trap
- Even though `internal` is in `TokenType`, **neither** `parse_type_declaration_modifiers()` **nor** `parse_member_declaration_modifiers()` handles `TokenType.INTERNAL`!
- Only `public`, `private`, and `protected` are accepted as explicit access modifiers in Genie.

### 3.3 Exact Modifier Placement (CRITICAL)
Modifiers **never** go before the declaration keyword (`def`, `class`, `prop`, etc.).

| Construct | WRONG (Vala-style) | RIGHT (Genie) |
| :--- | :--- | :--- |
| **Class** | `abstract class Foo` | `class abstract Foo` |
| **Private Class** | `private class Foo` | `class private Foo` (or `class _Foo`) |
| **Method** | `static def foo()` | `def static foo()` |
| **Async Static Method** | `public static async def foo()` | `def public static async foo()` |
| **Override Virtual** | `override def foo()` | `def override foo()` |
| **Property** | `readonly prop foo : int` | `prop readonly foo : int` |
| **Abstract Readonly Prop** | `readonly abstract prop foo : int` | `prop abstract readonly foo : int` (`readonly` goes **after** other modifiers!) |
| **Signal** | `virtual event changed()` | `event virtual changed()` |
| **Delegate (no target)** | `static delegate void Fn()` | `delegate static Fn()` |
| **Field (PRIVATE/STATIC)** | `private _x : int` or `static count : int` | **`x : private int`** / **`count : static int = 0`** (modifiers go **AFTER `:`**, BEFORE the type!) |
| **Constant** | `const MY_VAL : static int = 1` | `const MY_VAL : int = 1` (`static` is invalid on constants) |
| **Extern C function** | `extern def foo()` | `def extern foo()` |

### 3.4 `pass` Is a Statement, NOT a Declaration
- `pass` compiles to an empty statement inside a method, `if`, `while`, `for`, `case`, or `try` body.
- You **cannot** write `class Empty` with `pass` inside it — classes, interfaces, structs, and namespaces must contain at least one valid declaration (or omit empty types).

---

## 4. Variables, Types, Nullability, & Ownership

### 4.1 Local Variable Declarations
Two mutually exclusive forms:
1. **Type inference (`var`):**
   ```genie
   var count = 0
   var sb = new StringBuilder()
   // Block form:
   var
       a = 1
       b = "two"
   ```
2. **Explicit type (NO `var` keyword!):**
   ```genie
   count : int = 0
   iter : Gtk.TextIter            // uninitialized struct
   a, b : int                     // multiple declarations
   name : unowned string = info.get_name()
   ```
- **NEVER** combine `var` and `: Type` (`var x : int = 1` -> `syntax error, expected ':' but got identifier with previous 'var'`).
- **NEVER** put ownership before the variable name (`unowned string x = ...` -> syntax error). Always `x : unowned string = ...`.
- **Fields vs. Locals:** `var` inference is **only** for local variables inside blocks/methods. Class, struct, and namespace fields **always** require explicit `: Type` (e.g. `_items : list of string = new list of string`).

### 4.2 Nullability & Ownership Rules
- **Nullable:** Append `?` after the type (`string?`, `DateTime?`, `array of string?`).
- **Non-null cast:** `(!) expr` asserts non-null (like Vala `(!)`).
- **Safe downcast (returns `null` on mismatch):** `widget as Panel.Frame`
- **Forced C-style cast:** `(MyType) expr` (e.g., `(string) thread_path` for `ObjectPath`, `(Gtk.Widget) pane`).
- **Reference transfer:** `(owned) local_var`
- **Unowned vs. owned:**
  - Methods returning `unowned string` (like `FileInfo.get_name()`): use `name : unowned string = info.get_name()`, OR if storing long-term, `var name = info.get_name()` works in Vala/Genie because `var` copies an unowned string unless it's a struct/non-copyable; **however**, for clarity and safety with unowned references or non-refcounted types, `name : unowned string = ...` avoids unnecessary copies and dangling assumptions.
  - **Method parameters** default to `unowned` (`owned_by_default = false`); prefix type with `owned` to take ownership: `def take(s : owned string)`.
  - **Return types, `ref`, `out`, local variables, fields, and property types** default to `owned` (`owned_by_default = true`); use `unowned` to borrow.

---

## 5. First-Class `Gee` Integration & Generics (`of`)

Genie replaces Vala's `<T>` angle brackets with the `of` keyword and desugars two collection keywords directly to `libgee` (`--pkg gee-0.8`).

### 5.1 Only TWO Built-In Gee Shorthands Exist!
Inspecting `valagenieparser.vala` and `valagenietokentype.vala`:
1. **`list of T`** -> `Gee.ArrayList<T>`
   ```genie
   items : list of string = new list of string
   var items = new list of string
   items.add("alpha")
   assert(items.size == 1)
   assert(items.get(0) == "alpha")
   ```
2. **`dict of K, V`** -> `Gee.HashMap<K, V>`
   ```genie
   var counts = new dict of string, int
   counts.set("apples", 3)
   assert(counts.has_key("apples"))
   assert(counts.get("apples") == 3)
   ```

> **CRITICAL TRAP — NO `set` KEYWORD:**
> There is **NO** `set of T` shorthand in Genie! (`set` is `TokenType.SET` for property setters.)
> Use `Gee.HashSet of T` explicitly (with `uses Gee` or `Gee.HashSet`):
> ```genie
> uses Gee
> var seen = new HashSet of string()
> seen.add("hello")
> ```

### 5.2 Generic Parentheses Rule (Single & Multi-Argument!)
- **In type annotations followed by a comma (CRITICAL):** `parse_type_argument_list` greedily parses `,` as another type argument! Therefore, wrap type arguments in parentheses **both** for multi-argument generics (`dict of (string, int)`) **and** for **single-argument** generics (`list of (int)`, `Gee.HashSet of (string)`, `Box of (T)`) whenever another parameter or comma follows:
  ```genie
  // Single-arg generic BEFORE a comma MUST use parens: list of (int)
  def transform(items : list of (int), fn : IntMapper) : list of int
      return items

  def count_items(map : dict of (string, int), limit : int) : dict of (string, int)
      result : dict of (string, int) = new dict of string, int
      return result
  ```
- **In `new list of T` and `new dict of K, V` expressions:**
  - **NO parentheses around `K, V`** (`new dict of (string, int)` fails in `parse_object_or_array_creation_expression`!).
  - **NO trailing `()` constructor call** on `new list of ...` or `new dict of ...` (`new list of string()` or `new dict of string, int()` is a syntax/semantic error because the parser constructs a zero-arg `ObjectCreationExpression` directly and then interprets `()` as invoking the instance!).
  - By contrast, explicit `Gee.*` class instantiations (`new Gee.HashSet of string()`, `new Gee.HashMap of (string, int)(...)`) **do** take normal `(...)` constructor calls (needed whenever passing constructor arguments or using `Gee.HashSet`):
    ```genie
    var s = new Gee.HashSet of string()
    var custom = new Gee.HashMap of (string, int)()
    ```

### 5.3 Nested Generics Parser Trap (`list` / `dict` / `array` Inside `of`)
In `valagenieparser.vala` (`parse_type_argument_list`), the allowed tokens for type arguments are **only** `VOID`, `DYNAMIC`, `UNOWNED`, `WEAK`, and `IDENTIFIER`.
`LIST`, `DICT`, and `ARRAY` are separate keyword tokens, **NOT** `IDENTIFIER`!
- **REJECTED:** `list of list of string`
- **REJECTED:** `dict of (string, list of int)`
- **REJECTED:** `list of array of string`
- **WORKAROUND — Use `Gee.ArrayList` / `Gee.HashMap` (identifiers) for inner types:**
  ```genie
  uses Gee

  // Nested list of lists:
  var matrix = new list of Gee.ArrayList of string
  var row = new list of string
  row.add("cell")
  matrix.add(row)

  // Dict mapping string -> list of int:
  groups : dict of (string, Gee.ArrayList of int) = new dict of string, Gee.ArrayList of int
  ```

### 5.4 Generic Classes, Delegates, & Methods
- **Classes / Structs / Interfaces:** `of` goes right after the type name:
  ```genie
  class Box of T : Object
      value : T
      construct(v : T)
          value = v
  ```
- **Delegates:** `of` goes after the delegate name, before `(`:
  ```genie
  delegate Mapper of T, U(item : T) : U
  ```
- **Methods:** `of` goes **AFTER the return type** (or after `)` if `void`):
  ```genie
  def identity(x : T) : T of T
      return x
  ```

---

## 6. Arrays, Initializer Lists, & Slicing

### 6.1 Array Types & Allocation
- **Type syntax:** `array of string`, `array of int[,]`, `array of string?`
- **Inline fixed array:** `buf : int[16]`
- **Dynamic allocation:**
  ```genie
  var nums = new array of int[10]
  var grid = new array of double[3, 4]
  var empty_strs = new array of string[0]    // True 0-length empty array
  ```
- **Initialized array literal:**
  ```genie
  nums : array of int = {1, 2, 3}
  var inline_arr = new array of int = {10, 20, 30}
  ```

### 6.2 Empty `{}` Trap
- Genie's parser (`parse_initializer`) requires at least one expression inside `{ ... }` — `{}` is a **syntax error**!
- Use `new array of T[0]` for a true zero-length array.
- Use `{ null }` **only** when a C API expects a null-terminated `string[]` sentinel (and note that passing `string[]` to `const char * const *` C functions such as `gtk_widget_set_css_classes` may emit a benign GCC `-Wincompatible-pointer-types` warning unless suppressed).

### 6.3 Array & String Slicing
- `slice = arr[1:4]` (indices 1, 2, 3)
- `head = arr[:3]` (defaults start to `0`)
- `tail = arr[2:]` (defaults stop to `.length`)
- `copy = arr[:]`

---

## 7. OOP: Classes, Interfaces, Structs, Enums, Exceptions, Properties, & Signals

### 7.1 Classes & Interfaces
- **Class inheritance:** Base class first, then `implements` + comma-separated interfaces:
  ```genie
  class Chatbox : Ide.Pane implements GLib.Object, MyInterface
      _title : string
  ```
  - Note: If a class implements a GObject interface without inheriting another class, you **must** include `GLib.Object` (or `Object`) in the base/implements list (e.g. `class Chatbox : Object implements Ide.WorkspaceAddin` or `class Chatbox : Ide.WorkspaceAddin implements GLib.Object`).
- **Interface inheritance (prerequisites):** Interfaces use `:` and **commas** (NOT `implements`):
  ```genie
  interface NamedWidget : GLib.Object, Buildable
      def abstract get_label() : string
  ```

### 7.2 Constructors (`construct`, `init`, `final`)
- **Creation methods (`construct`):**
  ```genie
  class Person : Object
      name : string

      construct(name : string)
          self.name = name

      construct with_default()
          self("Anonymous")
  ```
  - Note: **`self`** is `this`, **`super`** is `base`.
  - If you write no `construct(...)`, Genie generates a default public no-arg constructor (protected if `abstract`).
- **GObject construct/static/class blocks (inside a class):**
  ```genie
  class Widget : Object
      init
          // GObject instance construct block
          pass
      init static
          // Static constructor (runs once per process)
          pass
      init class
          // GObject class_init block
          pass
      final
          // Destructor
          pass
  ```
- **Top-level `init` (file entry point):**
  ```genie
  init
      // implicit `args : array of string` is in scope
      print("Args: %d", args.length)

  // Or returning exit code:
  init : int
      return 0
  ```

### 7.3 Properties (`prop`)
```genie
class Config : Object
    _name : string = "default"

    // Auto-property (NOTE: getter is unowned by default unless custom!)
    prop count : int = 0

    // Read-only auto or custom property (`readonly` comes AFTER modifiers)
    prop virtual readonly label : string
        owned get
            return _name

    // Custom get/set/construct
    prop name : string
        get
            return _name
        set construct
            _name = value
```
- **Gotcha:** Auto-properties (`prop foo : string`) emit an **unowned** getter (`value_owned = false`) in Genie! If you need an owned getter (such as on D-Bus interfaces — see Section 10), write an explicit `owned get` block.

### 7.4 Signals (`event`) & `GObject.notify`
```genie
class Client : Object
    event connected()
    event virtual message_received(text : string)
        print(text)

// Connecting / disconnecting / emitting:
client.connected.connect(on_connected)
client.connected.disconnect(on_connected)
client.connected()
```
- **`GObject.notify` handler signature:** Genie omits the `sender : Object` first parameter on instance signal handlers, so `notify["prop-name"]` takes **only** `pspec : ParamSpec`:
  ```genie
  obj.notify["title"].connect(on_title_changed)

  def on_title_changed(pspec : ParamSpec)
      pass
  ```
- **Retaining refs across `owned` GTK4 parameters (e.g., `EventController`):** Storing a controller in a nullable field (like `_ctrl : Gtk.ShortcutController? = null`) and passing it to `widget.add_controller(_ctrl)` keeps a valid reference in `_ctrl` so you can later call `widget.remove_controller(_ctrl)` on teardown.
- **`[Flags]` empty mask:** Pass `0` for an empty `[Flags]` enum mask (e.g., `new Gtk.KeyvalTrigger(Gdk.Key.F8, 0)`).

### 7.5 Structs, Enums, & Exceptions
```genie
struct Point
    x : double
    y : double

enum Status
    READY
    RUNNING = 1
    DONE,   // trailing comma allowed; separated by comma or newline

exception ParseError
    INVALID_INPUT
    UNEXPECTED_EOF
```
- Notice `enum` values are separated by `,` or newline (`EOL`); `exception` codes are separated by newline (`EOL`).
- Throwing/raising an error: `raise new ParseError.INVALID_INPUT("bad token")`.
- Method declaring errors: `def parse(s : string) : int raises ParseError, GLib.Error`.

---

## 8. Methods, Delegates, Lambdas, & Contracts

### 8.1 Methods
```genie
def add(a : int, b : int = 0) : int
    return a + b

def split_pair(input : string, out first : string, ref count : int) : bool
    first = input
    count++
    return true
```
- `self` is implicit; omit return `: Type` for `void`.
- Variadic arguments: `def log(fmt : string, ...)` or `params`: `def sum(params vals : array of int) : int`.

### 8.2 Delegates & Lambdas (CRITICAL — NO `=>`!)
- Genie **DOES NOT HAVE** Vala's `=>` lambda syntax! (`=>` is tokenized as `TokenType.LAMBDA` in the scanner, **but the parser never accepts it**!)
- **Delegate declaration:**
  ```genie
  delegate Transform(x : int) : int
  delegate static StatelessFn(x : int) : bool   // [CCode (has_target = false)]
  ```
- **Lambda syntax uses `def` with UNTYPED parameter names:**
  ```genie
  // Single-expression lambda (MUST end at EOL/semicolon — cannot sit mid-argument-list!):
  sq : Transform = def(x) x * x

  // Multi-line block lambda (works anywhere an expression is expected):
  Idle.add(def()
      do_work()
      return false
  )
  ```
- **Lambda pitfalls:**
  1. **No parameter type annotations** inside `def(x)` (only `out`/`ref` + identifier are allowed). Therefore, the target delegate type **must** be known from context (`f : Transform = ...`, return type, or method parameter).
  2. **Single-expression lambdas require a terminator** (`EOL` or `;`). Writing `list.sort(def(a, b) strcmp(a, b))` fails with a syntax error because `)` follows the expression instead of `EOL`/`;`! Either use a **block lambda** (`def(a, b)\n    return strcmp(a, b)`) or pass a **named method** (`list.sort(_cmp)`).

### 8.3 Preconditions & Postconditions
Place `requires` and `ensures` at the **start of the indented method body**:
```genie
def clamp_positive(x : int) : int
    requires x >= 0
    ensures result >= 0
    return x
```

---

## 9. Control Flow, Operators, & `print` Quirks

### 9.1 Operators (English Words + C Symbols)
- Logical: `and` / `&&`, `or` / `||`, `not` / `!`
- Equality: `==` / `is`, `!=` / `is not`
- **Type check & cast:** **`x isa MyClass`** (NOT `x is MyClass`! In Genie, `is` means `==`!), `x as MyClass` (nullable cast)
- Membership: `x in collection`
- Ternary: `cond ? a : b`

### 9.2 Conditionals, Loops, & `case`
- **If / Else If / Else:** Genie uses **`else if`**, NOT `elif` (`elif` is only for `#elif` preprocessor!).
  ```genie
  if x > 0
      print("pos")
  else if x == 0
      print("zero")
  else
      print("neg")
  ```
  - Optional `do` for single-line bodies: `if ready do start()`
- **Case / When (Auto-Break, No Fallthrough):**
  ```genie
  case status
      when "ok", "done"
          handle_ok()
      when "err"
          handle_err()
      default
          handle_other()
  ```
- **Loops:**
  ```genie
  for var i = 0 to 10         // INCLUSIVE (0..10)!
      pass
  for var i = 10 downto 0     // INCLUSIVE (10..0)!
      pass
  for var item in items
      pass
  while running
      pass
  do
      step()
  while has_more()
  ```
- **Exceptions (`try` / `except` / `finally`):**
  ```genie
  try
      risky()
  except e : IOError
      warning(e.message)
  except
      warning("unknown error")
  finally
      cleanup()
  ```
  - **Cleanup that can throw inside `finally`:** If a method inside `finally` (such as `enumerator.close(null)`) can raise an `Error` and the enclosing method does not declare `raises`, wrap it in an inner `try ... except` + `pass`:
    ```genie
    finally
        if enumerator != null
            try
                enumerator.close(null)
            except
                pass
    ```
- **Locks:** `lock(mutex_obj)\n    critical_section()`

### 9.3 `print` vs `stdout.printf` Quirk
- `print` is a **Genie keyword** (`parse_print_expression`), **NOT** `GLib.print`!
- Genie automatically rewrites `print("hello")` -> `GLib.print("hello\n")` and `print("val=%d", x)` -> `GLib.print("val=%d\n", x)` and `print(obj)` -> `GLib.print("%s\n", obj)`.
- **Do NOT add a trailing `\n` to `print("...")`** unless you want an extra blank line.
- For exact formatting without an automatic newline (e.g., TAP or streaming), use `stdout.printf(...)` or `printerr(...)` (because `print` is always intercepted by `TokenType.PRINT`, even if you try to write `GLib.print`).

---

## 10. D-Bus & Async Programming in Genie

### 10.1 D-Bus Client Proxies (`[DBus]`)
```genie
[indent=4]

uses GLib

[DBus (name = "org.example.Service")]
interface ServiceProxy : Object
    // CRITICAL: D-Bus proxy properties MUST declare `owned get`!
    prop abstract model : string
        owned get

    // Async D-Bus methods must declare `raises Error` (or `GLib.DBusError, GLib.IOError`)
    def abstract async start_session(prompt : string) : ObjectPath raises Error
    def abstract async get_status(out state : string, out progress : double) raises Error

    // D-Bus signals use `event`
    event token_received(token : string)
    event session_closed(path : string)
```

**Key D-Bus Rules in Genie:**
1. **`owned get` on `[DBus]` properties:** Because auto-properties in Genie default to `unowned get`, a D-Bus `string` property without `owned get` fails or triggers ownership errors against GDBus proxy generation. Always indent `owned get` under `prop abstract ...`.
2. **`ObjectPath` casting:** Cast `ObjectPath` to `string` with `(string) thread_path` when passing to `Bus.get_proxy`.
3. **Connecting asynchronously (remember Section 4.1: NO `var` with `: Type`!):**
   ```genie
   proxy : ServiceProxy = yield Bus.get_proxy(
       BusType.SESSION,
       "org.example.Service",
       "/org/example/Service")
   ```
4. **Disconnecting signals cleanly:** Store or disconnect handlers when replacing proxies or tearing down:
   ```genie
   if _active_thread != null
       _active_thread.token_received.disconnect(_on_token_received)
   ```
5. **Detecting D-Bus service crashes/restarts:** Watch `g-name-owner` on the underlying `DBusProxy` (remember Genie's `notify` callback takes only `pspec : ParamSpec`, and disconnect it in teardown):
   ```genie
   var dbus_proxy = _inference as DBusProxy
   if dbus_proxy != null
       dbus_proxy.notify["g-name-owner"].connect(_on_name_owner_changed)

   def _on_name_owner_changed(pspec : ParamSpec)
       var dbus_proxy = _inference as DBusProxy
       if dbus_proxy != null and dbus_proxy.g_name_owner == null
           disconnected()
   ```

### 10.2 Async Methods (`def async`, `yield`, `.begin`, `.end`)
- Define: `def async fetch_data() : bool`
- Suspend inside `def async`: `var ok = yield other_async()`
- Fire-and-forget from sync code: `fetch_data.begin()`
- Run async code in a synchronous test / `init` using `MainLoop`:
  ```genie
  var loop = new MainLoop()
  var ok = false
  fetch_data.begin(def(obj, res)
      ok = fetch_data.end(res)
      loop.quit()
  )
  loop.run()
  assert(ok)
  ```
- **Coalescing `Idle.add` & teardown safety:** Store `_idle_id : uint = 0`, guard `if _idle_id == 0 do _idle_id = Idle.add(...)`, reset `_idle_id = 0` inside the callback before returning `false`, and cancel via `if _idle_id != 0 do Source.remove(_idle_id); _idle_id = 0` on widget teardown.
- **Lifecycle safety:** If an object can be unloaded/destroyed while an async method is suspended at `yield`, check a `_disposed` / `_unloaded` flag (and nullable fields) **after every `yield`**, and pass a `Cancellable` where supported.

---

## 11. C Interop, Attributes, & `libpeas-2` Plugins

### 11.1 Binding C Functions Inline
```genie
[CCode (cname = "panel_frame_set_visible_child", cheader_filename = "libpanel.h")]
def extern panel_frame_set_visible_child(frame : Panel.Frame, child : Panel.Widget)
```
- **Rule:** Never place `[ModuleInit]` in a `.vapi` file (VAPIs are declaration-only). Place `[ModuleInit]` in a compiled `.gs` file:
  ```genie
  [ModuleInit]
  def peas_register_types(module : TypeModule)
      var obj_module = module as Peas.ObjectModule
      if obj_module != null
          obj_module.register_extension_type(
              typeof(Ide.WorkspaceAddin),
              typeof(MyPlugin.Addin))
  ```
- **`.vapi` files must use Vala syntax** (not Genie) because `.vapi` declarations are parsed by Vala's parser.

### 11.2 Dynamic `GLib.Module` Plugins & Compact Types
- **Compact non-copyable types (`GLib.Module`):** `var loaded = (!) mod` tries to copy the compact instance and fails with `duplicating 'Module' instance`. Borrow with `loaded : unowned GLib.Module = (!) mod` or transfer with `loaded : GLib.Module = (owned) mod`.
- **Residency for GObject `GType`s:** `GLib.Module` has `free_function = "g_module_close"`, so when a `GLib.Module` variable leaves scope it closes the `.so`. Always call `loaded.make_resident()` if the module registers GObject classes, or `dlclose()` will invalidate their static `GType`s.
- **Exporting & calling C ABI symbols:**
  ```genie
  // In the plugin shared_module (.gs):
  [CCode (cname = "my_plugin_abi_version")]
  def my_plugin_abi_version() : int
      return 1

  // In the host loader (.gs):
  delegate static AbiFn() : int
  ptr : void* = null
  if loaded.symbol("my_plugin_abi_version", out ptr) and ptr != null
      var fn = (AbiFn) ptr
      var ver = fn()
  ```

---

## 12. Writing & Running Doctests in Genie (Flagship Guide)

`valac --doctest` extracts code blocks from `/** ... */` doc comments in `.gs` and `.vala` files, compiles the target codebase into a temporary shared library + `.vapi`, wraps each snippet into an executable harness, compiles and runs it, and reports results.

### 12.1 Supported Fence Formats
Place doctests inside any `/** ... */` doc comment attached to a file, namespace, class, struct, interface, enum, error domain, method, property, constant, field, or signal. A single `/** ... */` comment may contain multiple fenced blocks; each block is extracted and run as an independent test.

1. **Valadoc Native Fence (`{{{ ... }}}`):**
   ```genie
   /**
    * Adds two integers.
    *
    * {{{ #!genie
    * assert(MathUtils.add(2, 3) == 5)
    * }}}
    */
   ```
   - Also accepts `{{{ #!gs` or `#!` on the next line (`{{{\n * #!genie`).
   - `#!include:...` blocks are skipped by doctests.

2. **Markdown Fenced Code Block (```` ```...```` ):**
   ````genie
   /**
    * Multiplies two integers.
    *
    * ```genie
    * assert(MathUtils.mul(3, 4) == 12)
    * ```
    */
   ````
   - Also accepts ```` ```gs ```` or a bare ```` ``` ```` / `{{{` with no language tag (which defaults to Genie inside `.gs` files).
   - Non-Vala/Genie tags (`c`, `xml`, `sh`, `bash`, `text`, `none`, `json`, etc.) are automatically skipped.

### 12.2 Doctest Attributes (Comma-Separated After Language Tag)
| Attribute | Meaning |
| :--- | :--- |
| `ignore` | Skip compilation and execution (reported as `ignored` / `# SKIP ignored`). |
| `no_run` | Compile and link against target, do not execute binary. |
| `compile_fail` | Test **passes** if compilation fails, **fails** if compilation succeeds. |
| `should_fail` / `should_panic` | Compile and execute; test **passes** if binary exits non-zero or aborts (e.g., `assert` failure). |
| `throws` | Wrap the implicit `init` body in `try ... except _doctest_err : GLib.Error` (exiting 1 on uncaught error). Also enabled automatically if `raise` appears in the snippet. |

Examples:
- `{{{ #!genie,no_run`
- `{{{ #!genie,compile_fail`
- `{{{ #!genie,should_fail`
- `{{{ #!genie,throws`
- `{{{ #!genie,ignore`
- ```` ```genie,should_fail ````

### 12.3 Hidden Setup Lines (`# ` Prefix) & `## ` Escaping
Inside a doctest fence:
- Any line whose first non-whitespace characters are `# ` (hash + space) or lone `#` is **included when compiling the doctest** (with `# ` stripped, preserving indentation!) and **hidden when `libvaladoc` renders documentation**.
- To include a literal `#` line in both docs and code, escape it as `## ` (turns into `# `).
- **Important:** Do **NOT** put `# comment` mid-line (after code) — that is a Genie syntax error! Only leading `# ` at the start of a line is stripped by the doctest extractor. Use `// comment` for inline comments.

```genie
/**
 * Writes a greeting file.
 *
 * {{{ #!genie,throws
 * # var tmp = DirUtils.make_tmp("demo-XXXXXX")
 * # var path = Path.build_filename(tmp, "out.txt")
 * FileUtils.set_contents(path, "hi")
 * var content = ""
 * FileUtils.get_contents(path, out content)
 * assert(content == "hi")
 * # FileUtils.unlink(path)
 * # DirUtils.remove(tmp)
 * }}}
 */
```

### 12.4 Exact Genie Harness Auto-Wrapping Rules
Understanding how `DocTestExtractor` wraps your snippet prevents surprises:
1. **Comment margin stripping & dedent:** Strips `/**`, `*/`, and a single leading `* ` per line, then expands `# ` hidden lines, then dedents all non-empty lines by the minimum common leading space count (preserving relative nested indentation!).
2. **`[indent=N]` handling:** If the snippet includes `[indent=N]`, it is kept at the top and used as the indent width; otherwise `[indent=4]` is prepended automatically.
3. **`uses` hoisting:** Any top-level `uses ...` lines are hoisted right after `[indent=N]`.
4. **Entry point wrapping:**
   - If the snippet already defines a top-level `init` block or `def main(...)`, it is compiled **as-is** (only `[indent=N]` and `uses` are hoisted). Note: `,throws` only wraps implicit `init` bodies, so snippets with an explicit `init` (e.g., those defining helper classes) must handle errors with `try ... except`.
   - Otherwise, `init` is emitted and every body line is indented by `N` spaces (or wrapped in `try` / `except` when `throws` or `raise` is present).
5. **Trailing newline:** A trailing `\n` is **always** appended automatically so snippets never fail with EOF dedent errors.

### 12.5 Critical Visibility Rule for Doctests!
- `valac --doctest` compiles your `.gs` source files into a temporary shared library + `.vapi` (stripping any top-level `main` / `init`), and compiles each doctest **against that public `.vapi`**.
- Therefore, **doctests can ONLY call `public` symbols!**
- Remember Genie's visibility rule: any symbol starting with `_` (like `_find_call` or `_escape_attr`) is **`private`** and will **NOT** appear in the `.vapi`, so calling it from a doctest will fail to compile!
- Make testable helpers public (no leading `_`, e.g., `find_tool_call`, `parse_tool_name`, `escape_attr`) if you want them verified by doctests.

### 12.6 CLI & Meson Integration
**Direct CLI invocation:**
```bash
valac --doctest \
    --pkg glib-2.0 --pkg gio-2.0 --pkg gee-0.8 \
    src/tools/manifest.gs src/dbus.gs
```
All options:
- `--doctest` — extract, compile, and run doctests.
- `--doctest-no-run` — compile doctests without executing.
- `--doctest-filter=PATTERN` — run only tests whose `file - symbol (line N)` contains `PATTERN`.
- `--doctest-format=pretty|tap` — Rust-style output (`pretty`, default) or TAP v13 (`tap`).
- `--doctest-lib=PATH` — link doctests against a pre-built `.so` instead of building a target library from sources.
- `--save-temps` — keep `/tmp/vala-doctest-XXXXXX/` generated `.gs`/`.vapi`/binaries for debugging.

**Meson integration (`meson.build`):**
```meson
test('doctests', valac_exe,
    args: [
        '--doctest',
        '--doctest-format=tap',
        '--pkg=glib-2.0',
        '--pkg=gio-2.0',
        '--pkg=gee-0.8',
        meson.project_source_root() / 'src/tools/manifest.gs',
        meson.project_source_root() / 'src/dbus.gs',
    ],
    protocol: 'tap'
)
```

**Testing a plugin/module against a Meson `shared_library`:**
Pass the generated `.vapi` directory, library name, and `-Wl,-rpath` so both the doctest library and test binaries find the core `.h` and `.so`:
```meson
test('doctests-my-driver', valac_doctest,
    args: [
        '--doctest', '--doctest-format=tap',
        '--pkg=glib-2.0', '--pkg=gio-2.0', '--pkg=gee-0.8', '--pkg=gmodule-2.0',
        '--vapidir=' + meson.project_build_root(),
        '--pkg=gslicer-core',
        '-X', '-I' + meson.project_build_root(),
        '-X', '-L' + meson.project_build_root(),
        '-X', '-lgslicer-core',
        '-X', '-Wl,-rpath,' + meson.project_build_root(),
        meson.project_source_root() / 'drivers/my_vendor/driver.gs',
    ],
    depends: [gslicer_core_lib],
    protocol: 'tap',
)
```

### 12.7 Complete Genie Doctest Recipes
- **Recipe A — Testing a `Gee` `list` and `dict`:**
  ```genie
  /**
   * {{{ #!genie
   * uses Gee
   * var m = new dict of string, int
   * m.set("a", 1)
   * assert(m.get("a") == 1)
   * }}}
   */
  ```
- **Recipe B — Testing expected compile error & runtime assertion failure:**
  ```genie
  /**
   * {{{ #!genie,compile_fail
   * x : int = "not an int"
   * }}}
   *
   * {{{ #!genie,should_fail
   * assert(1 == 2)
   * }}}
   */
  ```
- **Recipe C — Testing custom classes / helper functions inside the snippet:**
  ```genie
  /**
   * {{{ #!genie
   * init
   *     var h = new LocalHelper()
   *     assert(h.ping() == "pong")
   *
   * class LocalHelper : Object
   *     def ping() : string
   *         return "pong"
   * }}}
   */
  ```

---

## 13. Vala -> Genie Quick Translation & Top AI Pitfalls

### 13.1 Vala -> Genie Syntax Table
| Concept | Vala | Genie |
| :--- | :--- | :--- |
| Indent | `{ ... }` | `[indent=4]` + 4 spaces + trailing `\n` |
| Imports | `using GLib;` | `uses GLib` (NEVER `uses Gio`) |
| Generics | `List<string>` | `list of string` / `dict of K, V` / `Gee.HashSet of T` |
| Inherit + iface | `class A : Base, IFoo` | `class A : Base implements IFoo` |
| Interface prereqs | `interface I : Object, J` | `interface I : Object, J` |
| Modifiers (method/class) | `public static async void f()` | `def public static async f()` |
| Modifiers (field) | `private static int _x;` | `_x : static int` (or `x : private static int`) |
| Typed local var | `int x = 5;` | `x : int = 5` (NEVER `var x : int = 5`) |
| Unowned local | `unowned string s = f();` | `s : unowned string = f()` |
| Empty array | `string[] a = {};` | `a : array of string = new array of string[0]` |
| Signal | `public signal void go();` | `event go()` |
| Type check | `x is Foo` | `x isa Foo` (`is` means `==`!) |
| Cast (safe / forced) | `x as Foo` / `(Foo) x` | `x as Foo` / `(Foo) x` |
| Lambda | `(x) => x + 1` | `def(x)\n    return x + 1` |
| Try / Catch / Throw | `try {} catch (Error e) {}` / `throw` | `try ... except e : Error ...` / `raise` |
| Switch | `switch (x) { case 1: break; default: break; }` | `case x\n    when 1\n        ...\n    default\n        ...` |
| `this` / `base` | `this`, `base` | `self`, `super` |
| Destructor | `~Foo() {}` | `final` |
| Empty block | `{}` | `pass` |

### 13.2 Top 12 Compiler Rejections to Avoid
1. Missing `[indent=4]` when indenting with spaces -> `expected a declaration after end of line`.
2. Missing trailing `\n` at EOF -> `expected dedent but got end of file`.
3. `uses Gio` -> `The namespace name 'Gio' could not be found`.
4. `list<string>` or `Gee.ArrayList<string>` -> `<T>` is rejected; use `of`.
5. `new set of string` -> there is no `set` keyword; use `new Gee.HashSet of string()`.
6. `list of list of string` -> nested `list`/`dict`/`array` rejected in `of`; use `list of Gee.ArrayList of string`.
7. `new dict of (string, int)()` -> omit parens and `()` on `new dict of K, V`.
8. `var x : int = 1` -> never mix `var` and `: Type`.
9. `private x : int` or `static def foo()` -> field modifiers go **after `:`**; method/class modifiers go **after `def`/`class`**.
10. `{}` empty initializer -> use `new array of T[0]` (or `{ null }` for null-terminated C `string[]`).
11. `x => x + 1` or `elif` or `x is MyClass` or `# inline comment` -> use `def(x)\n    return x + 1`, `else if`, `x isa MyClass`, `// inline comment`.
12. Calling `_private_fn()` in a doctest -> leading `_` makes symbols `private` and invisible in the doctest `.vapi`.
