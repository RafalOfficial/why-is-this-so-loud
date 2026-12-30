# try.ps1 SETUP.exe   Installs, starts, updates and removes the app for real. Only for throwaway PCs, such as those of GitHub.
# They have no sound card and no Bluetooth: the app has to live with that.
$dir = "$env:LOCALAPPDATA\Programs\Why Is This So Loud"; $exe = "$dir\why-is-this-so-loud.exe"; $setup = (Resolve-Path $args[0]).Path
function Must($ok, $what) { if ($ok) { "ok: $what" } else { throw "WRONG: $what" } }
# Only waits for the program itself: -Wait would also wait for the app that the setup starts again.
function Run($file, $how) { (Start-Process $file $how -PassThru).WaitForExit() }
Run $setup '/S'
Must (Test-Path $exe) 'it is installed'
$app = Start-Process $exe -PassThru; Start-Sleep 20
Must (-not $app.HasExited) 'it runs, also without sound and Bluetooth'
Must ($app.PriorityClass -eq 'High') 'it is quick on a busy PC'
Run $setup '/S'; Start-Sleep 5
Must ($app.HasExited) 'an update closes the old one'
Must ((Get-Process why-is-this-so-loud).Count -ge 1) 'and starts the new one'
Run "$dir\uninstall.exe" '/S'; Start-Sleep 6
Must (-not (Test-Path $exe)) 'it is uninstalled'
Must (-not (Get-Process why-is-this-so-loud -ErrorAction SilentlyContinue)) 'nothing of it runs'
Must (-not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' | Out-String | Select-String 'so-loud')) 'the start entry is gone'
Run $setup '/S'
Run "$dir\uninstall.exe" '/S /DELETEDATA'; Start-Sleep 6
Must (-not (Test-Path "$env:APPDATA\Why Is This So Loud")) 'the settings are gone when somebody wants that'
