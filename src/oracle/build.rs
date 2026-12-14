//! Compiles upstream's C (`units.toml`) from the pinned checkout into a static library and
//! binds its units and headers with bindgen (docs/PLAN.md §7.3). A header's `static inline`
//! functions are reached through wrappers bindgen writes, compiled with the rest. Without the
//! checkout, the crate builds unavailable (`cfg(oracle_unavailable)`): its API and tests are
//! compiled out.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The environment variable naming the upstream checkout.
const UPSTREAM_DIR_ENV: &str = "OPENSWOS_UPSTREAM_DIR";

/// The checkout's default place, from the workspace's root (`just upstream_fetch`).
const DEFAULT_UPSTREAM_DIR: [&str; 4] = ["target", "cache", "upstream", "OpenSWOS"];

/// The crate's folder, from the workspace's root.
const CRATE_DEPTH: usize = 2;

/// The cfg set when the oracle cannot be built.
const UNAVAILABLE_CFG: &str = "oracle_unavailable";

/// The static library of upstream's objects.
const LIBRARY: &str = "openswos_upstream";

/// The list of units.
const UNITS_FILE: &str = "units.toml";

/// The folder of the SDL shim, in `OUT_DIR`.
const SDL_SHIM_DIR: &str = "sdl_shim";

/// The SDL shim: upstream's SDL build (`SWOS_SDL_BUILD`) has headers include `<SDL.h>` for the
/// types they name (include/mod_api.h). The oracle compiles none of upstream's SDL code, so
/// those types are declared here, opaque or as SDL's integers: no SDL install is needed; and
/// `SDL_Delay`, which a fade's wait yields with (src/fade.c), the oracle's (`ffi::engine`); the
/// preferences path, its error and free, which src/swos_io.c's user folder asks without a HOME,
/// the oracle's (`ffi::save`: none).
const SDL_SHIM: &str =
    "/* The oracle's SDL shim (src/oracle/build.rs): the types upstream's headers name. */
#ifndef OPENSWOS_ORACLE_SDL_SHIM
#define OPENSWOS_ORACLE_SDL_SHIM
#include <stdint.h>
typedef struct SDL_Renderer SDL_Renderer;
typedef struct SDL_Window SDL_Window;
typedef struct SDL_Texture SDL_Texture;
typedef int32_t SDL_Keycode;
typedef uint8_t Uint8;
typedef uint16_t Uint16;
typedef uint32_t Uint32;
typedef uint64_t Uint64;
typedef int32_t Sint32;
typedef int64_t Sint64;
void SDL_Delay(Uint32 ms);
char *SDL_GetPrefPath(const char *org, const char *app);
const char *SDL_GetError(void);
void SDL_free(void *mem);
#endif
";

/// The shim's file name.
const SDL_SHIM_FILE: &str = "SDL.h";

/// The header that makes the replaced functions' definitions weak (`#pragma weak`), in
/// `OUT_DIR`: force-included in every unit.
const REPLACED_FILE: &str = "oracle_replaced.h";

/// What bindgen's wrappers of a header's `static` functions are called after: `<binding>`
/// then this, in `OUT_DIR` (bindgen adds `.c`).
const WRAPPERS_SUFFIX: &str = "_static";

/// `units.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Units {
    build: Build,
    unit: Vec<Unit>,
    #[serde(default)]
    header: Vec<Header>,
    data: Vec<DataUnit>,
}

/// How upstream's build compiles a unit.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    flags: Vec<String>,
    optimization: u32,
    defines: Vec<String>,
    include: String,
    include_dirs: Vec<String>,
    /// Upstream's functions the oracle's stubs replace (`ffi::stubs`): their definitions made
    /// weak, so the stubs are what links.
    #[serde(default)]
    replaced: Vec<String>,
}

/// A unit the tests call.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    path: String,
    functions: Vec<String>,
    /// Its globals, by name: bound as `static mut`.
    variables: Vec<String>,
    /// The constants it sees (enumerators, macros), by pattern.
    #[serde(default)]
    constants: Vec<String>,
    /// The types its tests read that no bound function or global reaches (a record behind a
    /// `void *`), by name.
    #[serde(default)]
    types: Vec<String>,
    /// Its functions compiled and bound under [`RENAMED_PREFIX`]'s name (a define for the unit
    /// alone), so a stub of the name may call upstream's.
    #[serde(default)]
    renamed: Vec<String>,
    /// Its file's `static` variables the tests read and write, by name: the unit is compiled
    /// through a file of the oracle's that includes it unchanged and gives each one's address
    /// and size ([`statics_file`]).
    #[serde(default)]
    statics: Vec<String>,
    /// The original's bugs corrected in it, those our port fixes with no switch
    /// (docs/PLAN.md §5.5): the unit is compiled from a copy of its file with them made
    /// ([`corrected_file`]).
    #[serde(default)]
    corrections: Vec<Correction>,
}

/// A correction of a unit's file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Correction {
    /// The file's text corrected: there once.
    from: String,
    /// What takes its place.
    to: String,
}

/// What a renamed function's name begins with.
const RENAMED_PREFIX: &str = "upstream_";

/// What the function giving a static's address is called: this, the unit's file stem, `_`, the
/// static's name (`oracle_static_league_split_s_pend`).
const STATIC_PREFIX: &str = "oracle_static_";

/// What the function giving a static's size in bytes is called: this, the unit's file stem, `_`,
/// the static's name (`oracle_static_size_squad_extras_s_cache`).
const STATIC_SIZE_PREFIX: &str = "oracle_static_size_";

/// What the file giving a unit's statics' addresses is called after: the unit's file stem, then
/// this, in `OUT_DIR`.
const STATICS_SUFFIX: &str = "_statics.c";

/// What a unit's file with its corrections made is called after: the unit's file stem, then
/// this, in `OUT_DIR`.
const CORRECTED_SUFFIX: &str = "_corrected.c";

impl Unit {
    /// The file compiled for it, of the checkout in `upstream`: its own, or with corrections
    /// the one [`corrected_file`] writes into `out`; with statics, the one [`statics_file`]
    /// writes there around it.
    fn source(&self, upstream: &Path, out: &Path) -> PathBuf {
        let own = upstream.join(&self.path);
        let source = if self.corrections.is_empty() {
            own
        } else {
            corrected_file(&own, out, self)
        };
        if self.statics.is_empty() {
            source
        } else {
            statics_file(&source, out, self)
        }
    }

    /// Its file's name without the extension.
    fn stem(&self) -> &str {
        Path::new(&self.path)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("a unit's file name")
    }

    /// The defines that rename its functions.
    fn renames(&self) -> Vec<String> {
        self.renamed
            .iter()
            .map(|function| format!("-D{function}={RENAMED_PREFIX}{function}"))
            .collect()
    }
}

/// A header whose `static inline` functions the tests call: bound, not compiled (its
/// wrappers are).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    path: String,
    functions: Vec<String>,
}

/// A unit of upstream's data: linked as the units need it, and its globals listed here bound
/// as `static mut` (the tables `world_extract` reads).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DataUnit {
    path: String,
    #[serde(default)]
    variables: Vec<String>,
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg({UNAVAILABLE_CFG})");
    println!("cargo::rerun-if-changed={UNITS_FILE}");
    println!("cargo::rerun-if-env-changed={UPSTREAM_DIR_ENV}");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let units: Units = toml::from_str(
        &fs::read_to_string(manifest.join(UNITS_FILE)).expect("the crate's units.toml"),
    )
    .expect("a valid units.toml");
    let upstream = env::var_os(UPSTREAM_DIR_ENV).map_or_else(
        || {
            let root = manifest
                .ancestors()
                .nth(CRATE_DEPTH)
                .expect("the workspace's root");
            DEFAULT_UPSTREAM_DIR
                .iter()
                .fold(root.to_path_buf(), |path, part| path.join(part))
        },
        PathBuf::from,
    );
    // The checkout the oracle reads upstream's data files from at run time.
    println!(
        "cargo::rustc-env=OPENSWOS_UPSTREAM_CHECKOUT={}",
        upstream.display()
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    let checked: Vec<PathBuf> = units
        .unit
        .iter()
        .map(|unit| &unit.path)
        .chain(units.data.iter().map(|data| &data.path))
        .map(|path| upstream.join(path))
        .collect();
    let headers: Vec<PathBuf> = units
        .header
        .iter()
        .map(|header| upstream.join(&header.path))
        .collect();
    if let Some(missing) = checked
        .iter()
        .chain(&headers)
        .find(|source| !source.is_file())
    {
        // Rerun once the checkout is there.
        println!("cargo::rerun-if-changed={}", upstream.display());
        println!(
            "cargo::warning=the oracle is unavailable: no {} (just upstream_fetch)",
            missing.display()
        );
        println!("cargo::rustc-cfg={UNAVAILABLE_CFG}");
        return;
    }
    for source in checked.iter().chain(&headers) {
        println!("cargo::rerun-if-changed={}", source.display());
    }
    let mut sources: Vec<PathBuf> = units
        .unit
        .iter()
        .map(|unit| unit.source(&upstream, &out))
        .chain(units.data.iter().map(|data| upstream.join(&data.path)))
        .collect();
    // The units that rename functions, compiled apart with their defines.
    let renaming: Vec<(PathBuf, Vec<String>)> = units
        .unit
        .iter()
        .filter(|unit| !unit.renamed.is_empty())
        .map(|unit| (unit.source(&upstream, &out), unit.renames()))
        .collect();
    let shim = sdl_shim(&out);
    for unit in &units.unit {
        let binding = Binding {
            path: &unit.path,
            functions: &unit.functions,
            variables: &unit.variables,
            constants: &unit.constants,
            types: &unit.types,
            wrapped: false,
            defines: unit.renames(),
            renamed: &unit.renamed,
        };
        bind(&upstream, &units.build, &binding, &out, &shim);
    }
    for data in units.data.iter().filter(|data| !data.variables.is_empty()) {
        let binding = Binding {
            path: &data.path,
            functions: &[],
            variables: &data.variables,
            constants: &[],
            types: &[],
            wrapped: false,
            defines: Vec::new(),
            renamed: &[],
        };
        bind(&upstream, &units.build, &binding, &out, &shim);
    }
    for header in &units.header {
        let binding = Binding {
            path: &header.path,
            functions: &header.functions,
            variables: &[],
            constants: &[],
            types: &[],
            wrapped: true,
            defines: Vec::new(),
            renamed: &[],
        };
        let wrappers = bind(&upstream, &units.build, &binding, &out, &shim)
            .unwrap_or_else(|| panic!("no static function of {} wrapped", header.path));
        sources.push(wrappers);
    }
    let replaced = replaced_header(&out, &units.build);
    let compiler = Compiler {
        upstream: &upstream,
        build: &units.build,
        shim: &shim,
        replaced: &replaced,
    };
    let mut objects = Vec::new();
    for (source, defines) in &renaming {
        sources.retain(|other| other != source);
        let mut unit = compiler.base();
        unit.file(source);
        for define in defines {
            unit.flag(define);
        }
        objects.extend(unit.compile_intermediates());
    }
    let mut library = compiler.base();
    library.files(&sources).objects(&objects);
    library.compile(LIBRARY);
}

/// Writes into `out` a copy of `unit`'s file, `own`, with its corrections made, and returns it.
/// Fails when the checkout's file does not hold a text corrected once: upstream changed it, and
/// the correction is to be made anew.
fn corrected_file(own: &Path, out: &Path, unit: &Unit) -> PathBuf {
    let mut text = fs::read_to_string(own).expect("the unit's file read");
    for Correction { from, to } in &unit.corrections {
        assert_eq!(
            text.matches(from.as_str()).count(),
            1,
            "{}: the text a correction of {UNITS_FILE} replaces is not there once:\n{from}",
            unit.path
        );
        text = text.replace(from.as_str(), to);
    }
    let file = out.join(format!("{}{CORRECTED_SUFFIX}", unit.stem()));
    fs::write(&file, text).expect("the corrected file written");
    file
}

/// Writes into `out` the file `unit` is compiled through when it has statics, and returns it:
/// `source` included unchanged, then for each static a function giving its address
/// ([`STATIC_PREFIX`], the file stem, the name) and one its size ([`STATIC_SIZE_PREFIX`]).
fn statics_file(source: &Path, out: &Path, unit: &Unit) -> PathBuf {
    let stem = unit.stem();
    let mut text = format!(
        "/* The oracle's way to {}'s statics (src/oracle/build.rs): the file, unchanged, then each\n \
         * static's address and size. */\n#include \"{}\"\n",
        unit.path,
        source.display()
    );
    for name in &unit.statics {
        text.push_str(&format!(
            "void *{STATIC_PREFIX}{stem}_{name}(void);\nvoid *{STATIC_PREFIX}{stem}_{name}(void) {{ return (void *)&{name}; }}\n"
        ));
        text.push_str(&format!(
            "unsigned long {STATIC_SIZE_PREFIX}{stem}_{name}(void);\nunsigned long {STATIC_SIZE_PREFIX}{stem}_{name}(void) {{ return (unsigned long)sizeof {name}; }}\n"
        ));
    }
    let file = out.join(format!("{stem}{STATICS_SUFFIX}"));
    fs::write(&file, text).expect("the statics' file written");
    file
}

/// Writes the SDL shim into `out`, and returns its folder.
fn sdl_shim(out: &Path) -> PathBuf {
    let dir = out.join(SDL_SHIM_DIR);
    fs::create_dir_all(&dir).expect("the shim's folder");
    fs::write(dir.join(SDL_SHIM_FILE), SDL_SHIM).expect("the shim written");
    dir
}

/// What bindgen binds of a unit or a header.
struct Binding<'a> {
    path: &'a str,
    functions: &'a [String],
    variables: &'a [String],
    constants: &'a [String],
    types: &'a [String],
    /// Whether its `static` functions are wrapped: a header's are (the wrappers include the
    /// file, so a unit's cannot be).
    wrapped: bool,
    /// The unit's own defines (its renames).
    defines: Vec<String>,
    /// Its functions bound under the renamed name.
    renamed: &'a [String],
}

impl Binding<'_> {
    /// The bindings' name: the file's, its dot an underscore (`random_c`, `math68k_h`).
    fn name(&self) -> String {
        Path::new(self.path)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a unit's file name")
            .replace('.', "_")
    }
}

/// The defines as `-D` arguments.
fn define_args(build: &Build) -> impl Iterator<Item = String> + '_ {
    build.defines.iter().map(|define| format!("-D{define}"))
}

/// Writes the header that makes `build`'s replaced functions weak into `out`, and returns its
/// path.
fn replaced_header(out: &Path, build: &Build) -> PathBuf {
    let mut text = String::from(
        "/* The functions the oracle's stubs replace (src/oracle/build.rs): made weak. */\n",
    );
    for function in &build.replaced {
        text.push_str(&format!("#pragma weak {function}\n"));
    }
    let path = out.join(REPLACED_FILE);
    fs::write(&path, text).expect("the replaced functions' header written");
    path
}

/// How upstream's C is compiled: the checkout, its build's settings, the SDL shim, the replaced
/// functions' header.
struct Compiler<'a> {
    upstream: &'a Path,
    build: &'a Build,
    shim: &'a Path,
    replaced: &'a Path,
}

impl Compiler<'_> {
    /// A `cc` build of upstream's flags, defines and includes, the replaced functions' header
    /// force-included.
    fn base(&self) -> cc::Build {
        let mut compiler = cc::Build::new();
        compiler
            .includes(
                self.build
                    .include_dirs
                    .iter()
                    .map(|dir| self.upstream.join(dir)),
            )
            .include(self.shim)
            .opt_level(self.build.optimization)
            .warnings(false)
            // Upstream's C warns a great deal by design (its Makefile turns most of it off).
            .flag("-w")
            .flag("-include")
            .flag(
                self.upstream
                    .join(&self.build.include)
                    .display()
                    .to_string(),
            )
            .flag("-include")
            .flag(self.replaced.display().to_string());
        for flag in &self.build.flags {
            compiler.flag(flag);
        }
        for define in define_args(self.build) {
            compiler.flag(define);
        }
        compiler
    }
}

/// Binds `binding`'s functions, globals and types into `<out>/<name>.rs`, every function with the
/// `C-unwind` ABI (a stub may unwind through it). A header's `static` functions are wrapped
/// in a C file of their own, returned. The SDL shim is in `shim`.
fn bind(
    upstream: &Path,
    build: &Build,
    binding: &Binding<'_>,
    out: &Path,
    shim: &Path,
) -> Option<PathBuf> {
    let source = upstream.join(binding.path);
    let name = binding.name();
    let wrappers = out.join(format!("{name}{WRAPPERS_SUFFIX}"));
    let mut builder = bindgen::Builder::default()
        .header(source.display().to_string())
        .clang_arg("-include")
        .clang_arg(upstream.join(&build.include).display().to_string())
        .clang_args(
            build
                .include_dirs
                .iter()
                .map(|dir| format!("-I{}", upstream.join(dir).display())),
        )
        .clang_arg(format!("-I{}", shim.display()))
        .clang_args(define_args(build))
        .clang_args(build.flags.iter().filter(|flag| flag.starts_with("-std=")))
        .override_abi(bindgen::Abi::CUnwind, ".*")
        .rust_edition(bindgen::RustEdition::Edition2024)
        .layout_tests(false)
        .wrap_static_fns(binding.wrapped)
        .wrap_static_fns_path(&wrappers)
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()));
    builder = builder.clang_args(&binding.defines);
    for function in binding.functions {
        let name = if binding.renamed.contains(function) {
            format!("{RENAMED_PREFIX}{function}")
        } else {
            function.clone()
        };
        builder = builder.allowlist_function(format!("^{name}$"));
    }
    for variable in binding.variables.iter().chain(binding.constants) {
        builder = builder.allowlist_var(format!("^{variable}$"));
    }
    for type_name in binding.types {
        builder = builder.allowlist_type(format!("^{type_name}$"));
    }
    let code = builder
        .generate()
        .unwrap_or_else(|error| panic!("bindgen on {}: {error}", source.display()))
        .to_string();
    let code = as_statics(&code, binding.variables)
        .unwrap_or_else(|variable| panic!("{variable} is not a global of {}", source.display()));
    fs::write(out.join(format!("{name}.rs")), code).expect("the bindings written");
    Some(wrappers.with_extension("c")).filter(|wrappers| binding.wrapped && wrappers.is_file())
}

/// `code` with each of `variables` declared a `static mut`. bindgen declares a global the
/// unit defines with a value it can evaluate as a Rust `const` holding that value; it is
/// redeclared as the global it is, bindgen's type kept. Each variable must be declared one
/// way or the other (a C `const` global as a `static`): its name is returned otherwise.
fn as_statics(code: &str, variables: &[String]) -> Result<String, String> {
    let mut code = code.to_owned();
    for variable in variables {
        let constant = format!("pub const {variable}: ");
        let declared = format!("pub static mut {variable}: ");
        if let Some(start) = code.find(&constant) {
            // (the type may hold a `;`, an array's: the value starts at the first ` = `)
            let declaration = &code[start + constant.len()..];
            let (ty, value) = declaration
                .split_once(" = ")
                .ok_or_else(|| variable.clone())?;
            let end = start
                + constant.len()
                + ty.len()
                + " = ".len()
                + value.find(';').ok_or_else(|| variable.clone())?;
            // (a C `char` array a string initialises is a `&[u8; N]` constant: the global is
            // the array)
            let ty = ty.strip_prefix('&').unwrap_or(ty);
            let global = format!("unsafe extern \"C\" {{\n    {declared}{ty};\n}}");
            code.replace_range(start..=end, &global);
        } else if !code.contains(declared.trim_end())
            && !code.contains(&format!("pub static {variable}:"))
        {
            // (bindgen breaks a long declaration's line after its colon, and declares a
            // `const` global without `mut`)
            return Err(variable.clone());
        }
    }
    Ok(code)
}
