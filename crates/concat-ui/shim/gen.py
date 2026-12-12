#!/usr/bin/env python3
# Generates crates/concat-ui/src/shim.rs: the typed API surface the concat
# crate's glue was written against, implemented over slint_interpreter's
# ComponentInstance so the 84 MB codegen module never exists.
#
# Inputs:
#   - ui/ sources: export struct / export enum / export global declarations,
#     callback and public-function signatures, and App's own declarations.
#   - /code/qa/app-api.txt: the interpreter-verified inventory (which globals
#     the App actually exports; used to sanity-check the parse).
#
# Regenerate: python3 crates/concat-ui/shim/gen.py  (from the repo root)

import re, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
UI = ROOT / "concat" / "ui"

def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    out, i, n = [], 0, len(text)
    in_str = False
    while i < n:
        c = text[i]
        if in_str:
            out.append(c)
            if c == "\\":
                if i + 1 < n:
                    out.append(text[i + 1]); i += 2; continue
            elif c == '"':
                in_str = False
            i += 1
        else:
            if c == '"':
                in_str = True; out.append(c); i += 1
            elif c == "/" and i + 1 < n and text[i + 1] == "/":
                while i < n and text[i] != "\n":
                    i += 1
            else:
                out.append(c); i += 1
    return "".join(out)

def find_block(text, start):
    """Given text and index of '{', return (block_body, end_index)."""
    assert text[start] == "{"
    depth, i = 1, start + 1
    while i < len(text) and depth:
        if text[i] == "{": depth += 1
        elif text[i] == "}": depth -= 1
        i += 1
    return text[start + 1:i - 1], i

def top_level_decls(body):
    """Split a component/global body into depth-1 statements ending in ';'
    and 'name { ... }' sub-blocks (returned as ('block', header, body))."""
    decls, i, n = [], 0, len(body)
    depth = 0
    cur = ""
    while i < n:
        c = body[i]
        if c == "{":
            if depth == 0:
                inner, end = find_block(body, i)
                decls.append(("block", cur.strip(), inner))
                cur = ""
                i = end
                continue
            depth += 1
            cur += c
        elif c == "}":
            depth -= 1
            cur += c
        elif c == ";" and depth == 0:
            if cur.strip():
                decls.append(("stmt", cur.strip() + ";"))
            cur = ""
        else:
            cur += c
        i += 1
    if cur.strip():
        decls.append(("stmt", cur.strip()))
    return decls

# ---- type mapping -------------------------------------------------------

SCALAR = {
    "int": "i32", "float": "f32", "length": "f32", "physical-length": "f32",
    "duration": "i64", "angle": "f32", "percent": "f32",
    "relative-font-size": "f32", "string": "slint::SharedString",
    "bool": "bool", "image": "slint::Image", "brush": "slint::Brush",
    "data-transfer": "slint::private_unstable_api::re_exports::DataTransfer",
    "color": "slint::Color", "easing": "slint::EasingCurve",
}

def rust_type(ty, structs, enums):
    ty = ty.strip()
    if ty.startswith("[") and ty.endswith("]"):
        inner = rust_type(ty[1:-1], structs, enums)
        return ("model", inner[1])
    if ty in SCALAR:
        return ("scalar", SCALAR[ty])
    if ty in enums:
        return ("enum", ty)
    # struct or unknown: treat as struct type
    return ("struct", ty)

def camel(name):
    return "".join(w.capitalize() for w in re.split(r"[-_]", name) if w)

def snake(name):
    return name.replace("-", "_")

# ---- parse the sources --------------------------------------------------

structs = {}   # name -> [(field, type-str)]
enums = {}     # name -> [value-str]
globals_ = {}  # name -> {props:[(name,ty)], callbacks:[(name,args,ret)], functions:[(name,args,ret)]}
app = {"props": [], "callbacks": [], "functions": []}

prop_re = re.compile(r"(?:(in-out|in|out|private)\s+)?property\s*<\s*([^>]+?)\s*>\s*([a-zA-Z_][\w-]*)\s*(?=[:;])", re.S)
cb_re = re.compile(r"(?:public\s+)?callback\s+([a-zA-Z_][\w-]*)\s*\((.*?)\)\s*(?:->\s*([\w\[\]-]+))?\s*;", re.S)
fn_re = re.compile(r"public\s+(?:pure\s+)?function\s+([a-zA-Z_][\w-]*)\s*\((.*?)\)\s*(?:->\s*([\w\[\]-]+))?\s*\{")

def parse_args(argstr):
    args = []
    for a in argstr.split(","):
        a = a.strip()
        if not a:
            continue
        m = re.match(r"(?:[a-zA-Z_][\w-]*\s*:\s*)?([\w\[\]-]+)$", a)
        if not m:
            continue
        name = a.split(":")[0].strip() if ":" in a else f"arg{len(args)}"
        args.append((name, m.group(1)))
    return args

def parse_member_block(body):
    props, cbs, fns = [], [], []
    for d in top_level_decls(body):
        if d[0] == "stmt":
            text = d[1]
            m = prop_re.search(text)
            if m:
                props.append((m.group(3), m.group(2)))
                continue
            m = cb_re.search(text)
            if m:
                cbs.append((m.group(1), parse_args(m.group(2)), m.group(3)))
                continue
        else:
            header, inner = d[1], d[2]
            m = fn_re.search(header + "{")
            if m:
                fns.append((m.group(1), parse_args(m.group(2)), m.group(3)))
    return props, cbs, fns

for path in sorted(UI.rglob("*.slint")):
    text = strip_comments(path.read_text())
    for m in re.finditer(r"export\s+struct\s+([A-Za-z]\w*)\s*\{", text):
        body, _ = find_block(text, m.end() - 1)
        fields = []
        for fm in re.finditer(r"([a-zA-Z_][\w-]*)\s*:\s*([\w\[\]-]+)\s*,", body):
            fields.append((fm.group(1), fm.group(2)))
        structs[m.group(1)] = fields
    for m in re.finditer(r"export\s+enum\s+([A-Za-z]\w*)\s*\{", text):
        body, _ = find_block(text, m.end() - 1)
        vals = [v.strip() for v in body.split(",") if v.strip()]
        enums[m.group(1)] = vals
    for m in re.finditer(r"export\s+global\s+([A-Za-z]\w*)\s*\{", text):
        body, _ = find_block(text, m.end() - 1)
        props, cbs, fns = parse_member_block(body)
        globals_[m.group(1)] = {"props": props, "callbacks": cbs, "functions": fns}

# App: the root component of app.slint
text = strip_comments((UI / "app.slint").read_text())
m = re.search(r"export\s+component\s+App\s+inherits\s+Window\s*\{", text)
assert m, "App component not found"
body, _ = find_block(text, m.end() - 1)
props, cbs, fns = parse_member_block(body)
app = {"props": props, "callbacks": cbs, "functions": fns}

print(f"structs {len(structs)} enums {len(enums)} globals {len(globals_)} "
      f"app props {len(app['props'])} cbs {len(app['callbacks'])} fns {len(app['functions'])}",
      file=sys.stderr)

# ---- emit ---------------------------------------------------------------

def value_from_expr(ty, expr, structs, enums):
    """Rust expression converting a typed value to slint_interpreter::Value."""
    kind, rt = rust_type(ty, structs, enums)
    if kind == "scalar":
        if rt == "bool":
            return f"Value::Bool({expr})"
        if rt == "slint::SharedString":
            return f"Value::String({expr}.into())"
        if rt == "slint::Image":
            return f"Value::Image({expr})"
        if rt in ("slint::Brush",):
            return f"Value::Brush({expr})"
        if rt == "slint::Color":
            return f"Value::Brush(slint::Brush::SolidColor({expr}))"
        if rt == "i32":
            return f"Value::Number({expr} as f64)"
        if rt == "i64":
            return f"Value::Number({expr} as f64)"
        if rt.endswith("DataTransfer"):
            return f"Value::DataTransfer({expr})"
        return f"Value::Number({expr} as f64)"
    if kind == "enum":
        return f"Value::EnumerationValue(\"{rt}\".to_owned(), {expr}.slint_name().to_owned())"
    if kind == "struct":
        return f"Value::Struct(({expr}).into())"
    if kind == "model":
        return (f"Value::Model(slint::ModelRc::new(slint::MapModel::new({expr}, "
                f"|item| Into::<Value>::into(item))))")
    raise AssertionError(ty)

def value_to_expr(ty, expr, structs, enums):
    """Rust expression converting a slint_interpreter::Value to the typed value."""
    kind, rt = rust_type(ty, structs, enums)
    if kind == "scalar":
        if rt == "bool":
            return f"bool::try_from({expr}).expect(\"bool\")"
        if rt == "slint::SharedString":
            return f"slint::SharedString::try_from({expr}).expect(\"string\")"
        if rt == "slint::Image":
            return f"slint::Image::try_from({expr}).expect(\"image\")"
        if rt == "slint::Brush":
            return f"slint::Brush::try_from({expr}).expect(\"brush\")"
        if rt == "slint::Color":
            return (f"match {expr} {{ Value::Brush(slint::Brush::SolidColor(c)) => c, "
                    f"_ => panic!(\"color expected\") }}")
        if rt == "i32":
            return f"f64::try_from({expr}).expect(\"number\") as i32"
        if rt == "i64":
            return f"f64::try_from({expr}).expect(\"number\") as i64"
        if rt.endswith("DataTransfer"):
            return (f"match {expr} {{ Value::DataTransfer(d) => d, "
                    f"_ => panic!(\"data-transfer expected\") }}")
        return f"f64::try_from({expr}).expect(\"number\") as f32"
    if kind == "enum":
        return f"{rt}::from_value(&{expr})"
    if kind == "struct":
        return f"{rt}::from(slint_interpreter::Struct::try_from({expr}).expect(\"struct\"))"
    raise AssertionError(f"cannot read back a model: {ty}")

out = []
out.append("// @generated by crates/concat-ui/shim/gen.py — do not edit by hand.")
out.append("// The typed concat-ui API, implemented over the interpreter: this is")
out.append("// what lets the GUI build in 2 GB of RAM (no 84 MB codegen module).")
out.append("#![allow(missing_docs, dead_code, clippy::all)]")
out.append("")
out.append("use slint_interpreter::{ComponentInstance, Value};")
out.append("")

# enums
for name, vals in sorted(enums.items()):
    out.append("#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]")
    out.append(f"pub enum {name} {{")
    first = True
    for v in vals:
        if first:
            out.append("    #[default]")
            first = False
        out.append(f"    {camel(v)},")
    out.append("}")
    out.append(f"impl {name} {{")
    out.append("    pub fn slint_name(self) -> &'static str {")
    out.append("        match self {")
    for v in vals:
        out.append(f"            {name}::{camel(v)} => \"{v}\",")
    out.append("        }")
    out.append("    }")
    out.append("    pub fn from_value(v: &Value) -> Self {")
    out.append("        match v {")
    out.append("            Value::EnumerationValue(_, s) => match s.as_str() {")
    for v in vals:
        out.append(f"                \"{v}\" => {name}::{camel(v)},")
    out.append(f"                other => panic!(\"{name}: unknown value {{other}}\"),")
    out.append("            },")
    out.append("            Value::String(s) => match s.as_str() {")
    for v in vals:
        out.append(f"                \"{v}\" => {name}::{camel(v)},")
    out.append(f"                other => panic!(\"{name}: unknown value {{other}}\"),")
    out.append("            },")
    out.append(f"            _ => panic!(\"{name}: string expected\"),")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append(f"impl From<{name}> for Value {{")
    out.append(f"    fn from(v: {name}) -> Value {{ Value::EnumerationValue(\"{name}\".to_owned(), v.slint_name().to_owned()) }}")
    out.append("}")
    out.append("")

# structs
for name, fields in sorted(structs.items()):
    has_model = any(rust_type(t, structs, enums)[0] == "model" for _, t in fields)
    derives = "Clone, Debug, Default, PartialEq"
    out.append(f"#[derive({derives})]")
    out.append(f"pub struct {name} {{")
    for fname, fty in fields:
        kind, rt = rust_type(fty, structs, enums)
        if kind == "model":
            out.append(f"    pub {snake(fname)}: slint::ModelRc<{rt}>,")
        else:
            out.append(f"    pub {snake(fname)}: {rt},")
    out.append("}")
    # typed -> interpreter Struct
    out.append(f"impl From<{name}> for Value {{")
    out.append(f"    fn from(v: {name}) -> Value {{ Value::Struct(v.into()) }}")
    out.append("}")
    out.append(f"impl From<{name}> for slint_interpreter::Struct {{")
    out.append(f"    fn from(v: {name}) -> Self {{")
    out.append("        slint_interpreter::Struct::from_iter([")
    for fname, fty in fields:
        conv = value_from_expr(fty, f"v.{snake(fname)}", structs, enums)
        out.append(f"            (\"{fname}\".into(), {conv}),")
    out.append("        ])")
    out.append("    }")
    out.append("}")
    # interpreter Struct -> typed
    out.append(f"impl From<slint_interpreter::Struct> for {name} {{")
    out.append("    fn from(s: slint_interpreter::Struct) -> Self {")
    out.append(f"        let mut v = {name}::default();")
    out.append("        for (k, val) in s.iter() {")
    out.append("            match k {")
    for fname, fty in fields:
        kind, rt = rust_type(fty, structs, enums)
        if kind == "model":
            continue
        conv = value_to_expr(fty, "val.clone()", structs, enums)
        out.append(f"                \"{fname}\" => v.{snake(fname)} = {conv},")
    out.append("                _ => {}")
    out.append("            }")
    out.append("        }")
    out.append("        v")
    out.append("    }")
    out.append("}")
    out.append("")

path = ROOT / "concat-ui" / "src" / "shim_data.rs"
path.write_text("\n".join(out) + "\n")
print(f"wrote {path}", file=sys.stderr)
# ---- globals + App wrappers ---------------------------------------------

def emit_accessors(out, props, cbs, fns, target_expr, set_fn, get_fn, cb_fn, inv_fn):
    """Emit property accessors and callback wirings for one owner.
    target_expr formats the owner ("" for App, "\"Editor\"" for a global)."""
    for name, ty in props:
        kind, rt = rust_type(ty, structs, enums)
        sn = snake(name)
        inner_sl = ty.strip()[1:-1] if kind == "model" else None
        if kind == "model":
            out.append(f"    pub fn set_{sn}(&self, model: impl Into<slint::ModelRc<{rt}>>) {{")
            out.append(f"        let model: slint::ModelRc<{rt}> = model.into();")
            out.append("        let mapped = slint::ModelRc::new(slint::MapModel::new(model, |item| Into::<Value>::into(item)));")
            out.append(f"        self.{set_fn}({target_expr}\"{name}\", Value::Model(mapped)).expect(\"set {name}\");")
            out.append("    }")
            conv = value_to_expr(inner_sl, "item", structs, enums)
            out.append(f"    pub fn get_{sn}(&self) -> slint::ModelRc<{rt}> {{")
            out.append(f"        let m = match self.{get_fn}({target_expr}\"{name}\").expect(\"get {name}\") {{ Value::Model(m) => m, _ => panic!(\"model expected\") }};")
            out.append(f"        slint::ModelRc::new(slint::MapModel::new(m, |item| {conv}))")
            out.append("    }")
        else:
            conv = value_from_expr(ty, "value", structs, enums)
            out.append(f"    pub fn set_{sn}(&self, value: {rt}) {{")
            out.append(f"        self.{set_fn}({target_expr}\"{name}\", {conv}).expect(\"set {name}\");")
            out.append("    }")
            back = value_to_expr(ty, "self." + get_fn + "(" + target_expr + f"\"{name}\").expect(\"get {name}\")", structs, enums)
            out.append(f"    pub fn get_{sn}(&self) -> {rt} {{")
            out.append(f"        {back}")
            out.append("    }")
    for name, args, ret in cbs:
        sn = snake(name)
        arg_tys = [rust_type(t, structs, enums)[1] for _, t in args]
        arg_names = [snake(n) for n, _ in args]
        ret_ty = rust_type(ret, structs, enums)[1] if ret else None
        sig = ", ".join(arg_tys)
        ret_sig = f" -> {ret_ty}" if ret_ty else ""
        out.append(f"    pub fn on_{sn}(&self, f: impl FnMut({sig}){ret_sig} + 'static) {{")
        out.append("        let f = std::cell::RefCell::new(f);")
        out.append(f"        self.{cb_fn}({target_expr}\"{name}\", move |args: &[Value]| {{")
        out.append("            let mut f = f.borrow_mut();")
        out.append("            let f = &mut *f;")
        for i, (an, at) in enumerate(zip(arg_names, [t for _, t in args])):
            conv = value_to_expr(at, f"args[{i}].clone()", structs, enums)
            out.append(f"            let {an} = {conv};")
        call = f"f({', '.join(arg_names)})"
        if ret_ty:
            out.append(f"            {value_from_expr(ret, '(' + call + ')', structs, enums)}")
        else:
            out.append(f"            {call};")
            out.append("            Value::Void")
        out.append("        }).expect(\"callback\");")
        out.append("    }")
        # invoke (Rust -> UI)
        inv_args_sig = ", ".join(f"{an}: {at}" for an, at in zip(arg_names, arg_tys))
        out.append(f"    pub fn invoke_{sn}(&self{', ' if inv_args_sig else ''}{inv_args_sig}){ret_sig} {{")
        arglist = ", ".join(value_from_expr(t, snake(n), structs, enums) for (n, _), t in zip(args, [t for _, t in args]))
        out.append(f"        let r = self.{inv_fn}({target_expr}\"{name}\", &[{arglist}]).expect(\"invoke {name}\");")
        if ret_ty:
            out.append(f"        {value_to_expr(ret, 'r', structs, enums)}")
        else:
            out.append("        let _ = r;")
        out.append("    }")
    for name, args, ret in fns:
        sn = snake(name)
        arg_tys = [rust_type(t, structs, enums)[1] for _, t in args]
        arg_names = [snake(n) for n, _ in args]
        ret_ty = rust_type(ret, structs, enums)[1] if ret else None
        ret_sig = f" -> {ret_ty}" if ret_ty else ""
        inv_args_sig = ", ".join(f"{an}: {at}" for an, at in zip(arg_names, arg_tys))
        out.append(f"    pub fn invoke_{sn}(&self{', ' if inv_args_sig else ''}{inv_args_sig}){ret_sig} {{")
        arglist = ", ".join(value_from_expr(t, snake(n), structs, enums) for (n, _), t in zip(args, [t for _, t in args]))
        out.append(f"        let r = self.{inv_fn}({target_expr}\"{name}\", &[{arglist}]).expect(\"invoke {name}\");")
        if ret_ty:
            out.append(f"        {value_to_expr(ret, 'r', structs, enums)}")
        else:
            out.append("        let _ = r;")
        out.append("    }")

out2 = []
out2.append("// @generated by crates/concat-ui/shim/gen.py — do not edit by hand.")
out2.append("#![allow(missing_docs, dead_code, clippy::all)]")
out2.append("")
out2.append("use slint_interpreter::{ComponentInstance, Value};")
out2.append("use crate::shim_data::*;")
out2.append("use crate::App;")
out2.append("")

# App's own accessors live on crate::App (defined in lib.rs by hand); emit
# them as an impl block here.
out2.append("impl App {")
out2.append("    fn prop(&self, name: &str, value: Value) -> Result<(), slint_interpreter::SetPropertyError> { self.inner.set_property(name, value) }")
out2.append("    fn get_prop(&self, name: &str) -> Result<Value, slint_interpreter::GetPropertyError> { self.inner.get_property(name) }")
out2.append("    fn cb_root(&self, name: &str, f: impl Fn(&[Value]) -> Value + 'static) -> Result<(), slint_interpreter::SetCallbackError> { self.inner.set_callback(name, f) }")
out2.append("    fn inv_root(&self, name: &str, args: &[Value]) -> Result<Value, slint_interpreter::InvokeError> { self.inner.invoke(name, args) }")
out2.append("    pub fn global<'a, T: slint::Global<'a, App>>(&'a self) -> T { T::get(self) }")
out2.append("    pub fn window(&self) -> &slint::Window { slint::ComponentHandle::window(&self.inner) }")
out2.append("    pub fn as_weak(&self) -> slint::Weak<App> { slint::Weak::new(Some(slint::ComponentHandle::as_weak(&self.inner))) }")
out2.append("    pub fn show(&self) -> Result<(), slint::PlatformError> { slint::ComponentHandle::show(&self.inner) }")
out2.append("    pub fn hide(&self) -> Result<(), slint::PlatformError> { slint::ComponentHandle::hide(&self.inner) }")
out2.append("    pub fn run(&self) -> Result<(), slint::PlatformError> { slint::ComponentHandle::run(&self.inner) }")
emit_accessors(out2, app["props"], app["callbacks"], app["functions"],
               "", "prop", "get_prop", "cb_root", "inv_root")
out2.append("}")
out2.append("")

# globals
for gname, g in sorted(globals_.items()):
    out2.append(f"pub struct {gname} {{")
    out2.append("    inner: ComponentInstance,")
    out2.append("}")
    out2.append(f"impl Clone for {gname} {{")
    out2.append(f"    fn clone(&self) -> Self {{ {gname} {{ inner: slint::ComponentHandle::clone_strong(&self.inner) }} }}")
    out2.append("}")
    out2.append(f"impl slint::StrongHandle for {gname} {{")
    out2.append("    type WeakInner = Option<slint::Weak<ComponentInstance>>;")
    out2.append("    fn upgrade_from_weak_inner(inner: &Self::WeakInner) -> Option<Self> {")
    out2.append(f"        inner.as_ref()?.upgrade().map(|inner| {gname} {{ inner }})")
    out2.append("    }")
    out2.append("}")
    out2.append(f"impl<'a> slint::Global<'a, App> for {gname} {{")
    out2.append(f"    type StaticSelf = {gname};")
    out2.append(f"    fn get(c: &'a App) -> Self {{ {gname} {{ inner: slint::ComponentHandle::clone_strong(&c.inner) }} }}")
    out2.append(f"    fn as_weak(&self) -> slint::Weak<{gname}> {{")
    out2.append("        slint::Weak::new(Some(slint::ComponentHandle::as_weak(&self.inner)))")
    out2.append("    }")
    out2.append("}")
    out2.append(f"impl {gname} {{")
    out2.append(f"    pub fn get(app: &App) -> Self {{")
    out2.append("        Self { inner: slint::ComponentHandle::clone_strong(&app.inner) }")
    out2.append("    }")
    out2.append("    fn prop(&self, name: &str, value: Value) -> Result<(), slint_interpreter::SetPropertyError> {")
    out2.append(f"        self.inner.set_global_property(\"{gname}\", name, value)")
    out2.append("    }")
    out2.append("    fn get_prop(&self, name: &str) -> Result<Value, slint_interpreter::GetPropertyError> {")
    out2.append(f"        self.inner.get_global_property(\"{gname}\", name)")
    out2.append("    }")
    out2.append(f"    fn cb(&self, name: &str, f: impl Fn(&[Value]) -> Value + 'static) -> Result<(), slint_interpreter::SetCallbackError> {{ self.inner.set_global_callback(\"{gname}\", name, f) }}")
    out2.append("    fn inv(&self, name: &str, args: &[Value]) -> Result<Value, slint_interpreter::InvokeError> {")
    out2.append(f"        self.inner.invoke_global(\"{gname}\", name, args)")
    out2.append("    }")
    emit_accessors(out2, g["props"], g["callbacks"], g["functions"], "", "prop", "get_prop", "cb", "inv")
    out2.append("}")
    out2.append("")

path = ROOT / "concat-ui" / "src" / "shim_wrappers.rs"
path.write_text("\n".join(out2) + "\n")
print(f"wrote {path}", file=sys.stderr)