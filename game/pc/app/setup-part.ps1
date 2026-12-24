# For the rehearsals (test.ps1, defender.ps1), dot-sourced: `SetUpByScript $exe` runs setup.ps1's own part for this program, with the
# built one in place of the downloads, and gives back what it said. What did not work is in $script:wrong.
$setup = "$PSScriptRoot\..\setup.ps1"
$ast = [Management.Automation.Language.Parser]::ParseFile($setup, [ref]$null, [ref]$null)
foreach ($function in $ast.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -in 'Say', 'Part' }, $false)) { Invoke-Expression $function.Extent.Text }
$section = [regex]::Match((Get-Content $setup -Raw), '(?s)# --- LumaGame on the PC.*?(?=# --- What is left)').Value
$menu = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\LumaGame.lnk"

function SetUpByScript([string]$exe) {
    $downloads = "$env:TEMP\lumapc-from"
    New-Item -ItemType Directory -Force "$downloads\pc-app" | Out-Null
    Copy-Item $exe "$downloads\pc-app\lumapc.exe" -Force
    ConvertTo-Json @{ version = 'rehearsal'; commit = 'rehearsal'; sha256 = (Get-FileHash $exe).Hash } | Set-Content "$downloads\pc-app\lumapc.json"
    $From = "$downloads\pc"
    $Check = $false
    $script:wrong = @()
    $script:taken = $false
    & { Invoke-Expression $section } 6>&1 | Out-String
}
