@echo off
setlocal
cd /d "%~dp0"
title Publier Riftcom
set "NOTAG="

where git >nul 2>&1
if errorlevel 1 (
  echo Git est introuvable. Installe Git for Windows.
  goto fin
)

rem --- Version lue dans Cargo.toml
set "VERSION="
for /f "tokens=2 delims==" %%V in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%V"
set "VERSION=%VERSION: =%"
set "VERSION=%VERSION:"=%"
if "%VERSION%"=="" (
  echo Impossible de lire la version dans Cargo.toml.
  goto fin
)

rem --- La meme version doit figurer dans les deux applications
for %%F in ("apps\desktop\src-tauri\tauri.conf.json" "apps\server-desktop\src-tauri\tauri.conf.json") do (
  findstr /c:"\"version\": \"%VERSION%\"" %%F >nul
  if errorlevel 1 (
    echo La version %VERSION% ne correspond pas a celle de %%~F
    goto fin
  )
)

for /f %%B in ('git rev-parse --abbrev-ref HEAD') do set "BRANCH=%%B"
if /i not "%BRANCH%"=="main" (
  echo Branche actuelle : %BRANCH%. Branche attendue : main.
  goto fin
)

rem --- Le tag existe-t-il deja ?
git rev-parse -q --verify "refs/tags/v%VERSION%" >nul 2>&1
if not errorlevel 1 set "NOTAG=1"
for /f %%T in ('git ls-remote --tags origin "refs/tags/v%VERSION%"') do set "NOTAG=1"

git add .

rem --- Garde-fou : aucun fichier personnel ne doit partir
git ls-files | findstr /i /r "\.key$ \.lnk$ \.bat$ salon\.json settings\.json riftcom_.*\.json" >"%TEMP%\riftcom_sensibles.txt"
for %%S in ("%TEMP%\riftcom_sensibles.txt") do if %%~zS GTR 0 (
  echo.
  echo STOP : ces fichiers ne devraient pas etre envoyes sur GitHub :
  type "%TEMP%\riftcom_sensibles.txt"
  git reset >nul 2>&1
  goto fin
)

echo.
echo Version : %VERSION%     Branche : %BRANCH%
if defined NOTAG echo Le tag v%VERSION% existe deja : seul le code sera envoye, sans nouveaux installeurs.
echo.
echo Fichiers modifies :
git status --short
echo.
set "REP="
set /p "REP=Envoyer vers GitHub ? (O/N) : "
if /i not "%REP%"=="O" (
  git reset >nul 2>&1
  echo Annule.
  goto fin
)

git diff --cached --quiet
if errorlevel 1 (
  git commit -m "Riftcom %VERSION%"
  if errorlevel 1 (
    echo Echec du commit.
    goto fin
  )
) else (
  echo Aucun changement a enregistrer.
)

git push
if errorlevel 1 (
  echo Echec du push.
  goto fin
)

if defined NOTAG goto ok

set "REP="
set /p "REP=Creer le tag v%VERSION% et lancer la fabrication des installeurs ? (O/N) : "
if /i not "%REP%"=="O" goto ok

git tag "v%VERSION%"
git push origin "v%VERSION%"
if errorlevel 1 (
  echo Echec de l'envoi du tag.
  goto fin
)
echo.
echo Tag v%VERSION% envoye. Les installeurs sont en construction (15 a 30 minutes).
start "" "https://github.com/caterkiller2006/riftcom/actions"

:ok
echo.
echo Termine.

:fin
echo.
pause
endlocal
