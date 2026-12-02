//! The Gradle init script that sets the version and switches Gradle's own signing off (D12).

use droidless_core::{Error, Result, Stage};

use crate::gradle::module_path;

/// Single-quotes `text` for Groovy, escaping `\` and `'`.
pub(crate) fn groovy_string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        if matches!(c, '\\' | '\'') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// The init script for `module`: every variant's output gets `version_code` (and `version_name`
/// when set) and every signing config of the module is set to none.
///
/// # Errors
///
/// Fails in the `config` stage when the module is not a module path or the name holds a control
/// character.
pub fn init_script(module: &str, version_code: u32, version_name: Option<&str>) -> Result<String> {
    let path = module_path(module)?;
    if version_name.is_some_and(|name| name.chars().any(char::is_control)) {
        return Err(Error::new(
            Stage::Config,
            "version in droidless.yml holds a control character",
        )
        .with_fix("remove it from version"));
    }
    let name_line = version_name.map_or_else(String::new, |name| {
        format!(
            "                    o.versionName.set({})\n",
            groovy_string(name)
        )
    });
    Ok(format!(
        "// Written by droidless: sets the version of the bundle and switches Gradle's own signing off.
gradle.beforeProject {{ p ->
    if (p.path == {path}) {{
        p.plugins.withId('com.android.application') {{
            def ac = p.extensions.getByName('androidComponents')
            ac.finalizeDsl {{ ext ->
                // AGP 9 overloads setSigningConfig, so `signingConfig = null` is ambiguous in
                // Groovy: call the DSL's own setter, the one taking an ApkSigningConfig, by name.
                def unsign = {{ d ->
                    def set = d.getClass().methods.find {{
                        it.name == 'setSigningConfig' && it.parameterTypes.length == 1 &&
                            it.parameterTypes[0].name == 'com.android.build.api.dsl.ApkSigningConfig'
                    }}
                    if (set == null) {{ d.signingConfig = null }} else {{ set.invoke(d, [null] as Object[]) }}
                    if (d.signingConfig != null) {{
                        throw new GradleException('droidless could not switch the signing of ' + d.name + ' off')
                    }}
                }}
                unsign(ext.defaultConfig)
                ext.productFlavors.each {{ unsign(it) }}
                ext.buildTypes.each {{ unsign(it) }}
            }}
            ac.onVariants(ac.selector().all()) {{ v ->
                v.outputs.each {{ o ->
                    o.versionCode.set({version_code})
{name_line}                }}
            }}
        }}
    }}
}}
",
        path = groovy_string(&path),
    ))
}

#[cfg(test)]
#[path = "init_script_test.rs"]
mod tests;
