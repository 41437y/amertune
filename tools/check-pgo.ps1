<#
.SYNOPSIS
    Verifie qu'une construction avec profil (PGO) s'est vraiment servie du profil.

.DESCRIPTION
    Le compilateur ne dit rien quand aucune fonction n'est reconnue : il suffit d'une
    fonctionnalite de plus demandee a windows ou windows-sys pour renommer toutes les
    fonctions, et l'exe sort sans optimisation (arrive le 26/12/2026). Deux controles :
      - les crates du projet portent encore le nom que le profil connait. Ces noms sont lus
        dans le journal d'une construction bonne, faite avec le meme profil ;
      - le journal montre quelques fonctions sans profil, mais pas trop. Aucune n'est un
        signe de panne : le code change toujours un peu entre le profil et la version.
    Le journal doit venir d'une construction faite dans un dossier vide.
    Sort en erreur si un controle echoue.

.EXAMPLE
    .\tools\check-pgo.ps1 -TargetDir target\pgo-5\alderlake -Log target\pgo-5\alderlake.log -Reference D:\journaux\build-1.4.4-alderlake.log
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$TargetDir,
    [Parameter(Mandatory = $true)][string]$Log,
    [Parameter(Mandatory = $true)][string]$Reference,
    [int]$Most = 105
)

# Limite a 105 pour la 1.5.2 : 101 fonctions sans profil (famille alderlake). Leur code a change, ou
# elles sont nouvelles, depuis l'enregistrement du profil. Elles restent optimisees, mais sans ses
# mesures. La plupart servent au demarrage, aux menus, aux reglages et aux sauvegardes ; une
# vingtaine sert a chaque image (dessin, cadence, entrees, premiere personne).
# Cette limite vaut pour alderlake et x86-64-v3. Pour la 1.5.2 seulement : -Most 113 pour x86-64-v2
# (109 fonctions) et -Most 125 pour x86-64-v4 et znver4 (121). Ces familles partaient deja de plus haut
# en 1.5.1 (100 et 112, contre 92) ; les 10 fonctions nouvelles sont les memes dans les cinq familles.
# Profil a refaire pour une version suivante, code fige ; revenir alors a une limite plus basse.
#   larp_formats : (generique), gfx::Movie::classes
#   larp_hle : (generique), modules::gameinput::mouse::Bindings (x2),
#     modules::gameinput::playstation::host (x2), settings::dyn_lod::Config::initialize,
#     modules::gameinput::HUB, modules::lifecycle::end_title, settings::share::import_file,
#     modules::gameinput::mouse::store, modules::xgameui::text_entry_async,
#     settings::Opt::written, modules::gameinput::Hub::poll, firstperson::selecting,
#     achievements::write_atomic_bytes, runtime::set_title, settings::lod_scale_once,
#     settings::load, settings::asking, mousehook::hud_comp_visible,
#     native_settings::widgets::apply, native_settings::widgets::lookup,
#     native_settings::widgets::publish, modules::files::translate,
#     modules::kernel::TerminateProcess, modules::lifecycle::CreateWindowExA,
#     modules::lifecycle::CreateWindowExW, modules::xgamesave::quota_async,
#     modules::xgamesave::delete_async, modules::xgamesave::close_provider,
#     modules::xgamesave::container_info, modules::xgamesave::enumerate_blobs,
#     modules::xgamesave::create_container, modules::xgamesave::initialize_async,
#     modules::xgamesave::enumerate_containers, modules::xgamesave::read,
#     settings::look::help_of, settings::menu::act_on, settings::extra::default_of,
#     settings::extra::controls_path, settings::extra::set, settings::extra::fixed,
#     settings::share::export, modules::gameinput::host::keys,
#     modules::gameinput::mouse::build_bindings, modules::gameinput::mouse::format_binding,
#     modules::gameinput::mouse::preset_entries, modules::gameinput::mouse::apply_profile_to,
#     modules::gameinput::mouse::handle_window_message,
#     modules::gameinput::mouse::with_preset_additions, modules::gameinput::fp_aim::state_event,
#     modules::gameinput::fp_aim::filter, modules::gameinput::menu_share::PAGE
#   larp_gpu : host::Meter, mips::compact_soon, dlssfg::present, pipeline::make::progress,
#     host::Host::sweep, host::Meter::frame_at, draw::State::before_shown_target, host::create,
#     host::alt_enter, mips::read_into, frame::wait, heaps::put_back, dlssfg::dispatched,
#     cardmem::summary, overlay::perf::sampler::frame, mips::Memory::drop,
#     heaps::take
#   larp : main, run::run, ziplogs::run, run::menu_choices (x13)
#   larp_game : prompts::read_icons, prompts::input_labels,
#     prompts::key_label, prompts::hook::keep, prompts::hook::serve,
#     prompts::hook::install, prompts::hook::redrawn
#   larp_core : policy::ensure_outside_repo
#   larp_loader : crash::append_to_log, crash::handler
#   fp_drivecam : firstperson::on_orient_apply
#   core : 2 fonctions generiques

$ErrorActionPreference = "Stop"
$bad = @()

$known = @{}
foreach ($m in Select-String -LiteralPath $Reference -Pattern "(Cs[0-9A-Za-z]+_)(\d+)(larp_[a-z]+)" -AllMatches | ForEach-Object { $_.Matches }) {
    # (Le nombre est la longueur du nom : ce qui suit n'en fait pas partie.)
    $crate = $m.Groups[3].Value
    if ([int]$m.Groups[2].Value -eq $crate.Length) { $known[$crate] = $m.Groups[1].Value + $m.Groups[2].Value + $crate }
}
if ($known.Count -lt 3) { throw "Le journal de reference ne donne que $($known.Count) nom(s) de crate : $Reference" }
$deps = Join-Path $TargetDir "x86_64-pc-windows-msvc\release\deps"
foreach ($crate in $known.Keys | Sort-Object) {
    $libs = @(Get-ChildItem -LiteralPath $deps -Filter "lib$crate-*.rlib" -File)
    if ($libs.Count -ne 1) { $bad += "$crate : $($libs.Count) fichier .rlib au lieu d'un (le dossier etait-il vide ?)"; continue }
    & "$env:SystemRoot\System32\findstr.exe" /m /l "/c:$($known[$crate])" $libs[0].FullName | Out-Null
    if ($LASTEXITCODE -ne 0) { $bad += "$crate a change de nom : le profil ne connait plus aucune de ses fonctions" }
}

$lost = @(Select-String -LiteralPath $Log -Pattern "control flow change").Count
$built = @(Select-String -LiteralPath $Log -Pattern "^\s+Compiling ").Count
if ($built -lt 50) { $bad += "le journal ne montre que $built crates compiles : il vient d'une construction partielle, son compte ne dit rien" }
if ($lost -eq 0) { $bad += "aucune fonction signalee sans profil : le profil n'a sans doute pas servi" }
if ($lost -gt $Most) { $bad += "$lost fonctions sans profil, plus de $Most" }

if ($bad.Count -gt 0) { throw ("Profil (PGO) non applique ou perdu :`n  - " + ($bad -join "`n  - ")) }
Write-Host "Profil applique : $($known.Count) crates reconnus, $lost fonctions sans profil, $built crates compiles."
