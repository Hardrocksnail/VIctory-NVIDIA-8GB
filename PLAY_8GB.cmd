@echo off
setlocal
rem VIctory-NVIDIA-8GB: starts the title in the Series S profile, for PCs with an 8 GB RTX card and
rem about 32 GB of RAM, where the Series X profile and ray tracing do not fit (README, "About this
rem fork"). The settings are those of scripts\play-foxhound.ps1 with the Series S profile.
rem
rem Usage: drag your copy's game_scarlett_master.exe onto this file, or make a shortcut to this
rem file with that path as its argument:
rem   PLAY_8GB.cmd "D:\path\of\your\copy\game_scarlett_master.exe" [nodlss] [-Preload] [dryrun]
rem (or set VICTORY_GAME_EXE to that path). Build first: cargo build --release --locked -p victory
rem
rem   nodlss    no DLSS and no frame generation
rem   -Preload  `victory preload` first: every shader and pipeline made ahead (long; stopped, it
rem             goes on where it was the next time; the F1 menu's PRELOAD SHADERS does this)
rem   dryrun    shows the settings and exits without starting the title (for checks)
rem
rem DLSS (720p scene to 1080p) and 2x DLSS frame generation are used when NVIDIA's files are in
rem nvidia-sdk\ (Get-NVIDIA-DLSS.cmd fetches them from NVIDIA once) or VICTORY_STREAMLINE_DIR, and,
rem for frame generation, an RTX 40 or 50 card with hardware-accelerated GPU scheduling on.
rem
rem The F1 menu works as with the fork's own launcher: its choices are saved in
rem victory-settings.txt beside this file and applied over the settings below at every start;
rem SAVE AND RESTART NOW starts this file again. Its CONSOLE and SERIES X PICTURE are not used.
rem Plain ASCII: cmd reads this file in the console's code page.
cd /d "%~dp0"
set "LOGDIR=%LOCALAPPDATA%\victory\logs"
set "LOG=%LOGDIR%\play-8gb.err.log"
set "MENUFILE=%~dp0victory-settings.txt"

set "GAME="
if defined VICTORY_GAME_EXE set "GAME=%VICTORY_GAME_EXE%"
set "NODLSS="
set "PRELOAD="
set "DRYRUN="
if /i "%VICTORY_PRELOAD%"=="1" set "PRELOAD=1"
for %%A in (%*) do (
  if /i "%%~A"=="nodlss" set "NODLSS=1"
  if /i "%%~A"=="-Preload" set "PRELOAD=1"
  if /i "%%~A"=="dryrun" set "DRYRUN=1"
  if /i "%%~xA"==".exe" set "GAME=%%~fA"
)
if not defined GAME goto nogame
if not exist "%GAME%" goto nogame
for %%G in ("%GAME%") do set "GAMEDIR=%%~dpG"
set "GAMEDIR=%GAMEDIR:~0,-1%"
if not exist "%~dp0target\release\victory.exe" goto nobuild

rem Start clean: switches of an earlier start (the F1 menu's restart inherits them) go; where
rem your files are stays.
for /f "delims==" %%V in ('set VICTORY_ 2^>nul') do call :clear %%V

rem Submission and copy machinery
set VICTORY_THIN=1
set VICTORY_JOIN_PARTS=8
set VICTORY_RELAY=2
set VICTORY_RELAY_COPY=1
set VICTORY_WIDE_BACK=1
set VICTORY_CARD_REHASH_RUNS=1
set VICTORY_JOIN_COPIES=1
set VICTORY_CARD_STEPS=2
rem Measured 2026-11-28 on this RTX 4060 Laptop (Series S, DLSS Quality, 150 s in the world):
rem these four took the median from 17.0 to 18.6 fps and the lowest free RAM from 0.3 to 0.7 GB.
rem The card is not kept awake; placed copies keep their order (Vice-Tay: half the submit
rem thread's work); heaps' records are not checked again (VI-BR-PORT: 44 to 29 ms of preparing
rem a frame on a 4060 Laptop); small textures in 4 KiB placements, the default (Vice-Tay: some
rem 3 GB less RAM and VRAM than 64 KiB).
set VICTORY_CARD_AWAKE=0
set VICTORY_PLACED_ORDER=1
set VICTORY_HEAP_RECHECK=0
set VICTORY_CARD_BUFFERS_MIN_KB=64
set VICTORY_INDIRECT_WINDOW=1
set VICTORY_INDIRECT_BATCH=2
set VICTORY_UPLOAD_AHEAD=1
set VICTORY_SHOW_AFTER=1
set VICTORY_MAP_THREADS=1
set VICTORY_WC_NO_BACK=1
set VICTORY_WC_NO_BACK_MIN_KB=1024
set VICTORY_SOFT_VIEWS=copies
rem Textures
set VICTORY_TEXTURE_POOL=1
set VICTORY_RIPE_BLOCKS=0
set VICTORY_TEXTURE_NO_WAIT=1
set VICTORY_TEXTURE_CATCHUP=0
set VICTORY_TEXTURE_STAGE_MS=16
set VICTORY_LEVELS_ON_DEMAND=0
set VICTORY_PRELUDE_UPLOADS=1
set VICTORY_SHOW_NEW_LATER=1
set VICTORY_TABLED_REREAD=1
set VICTORY_QUEUE_HOST_TEXTURES=0
rem Descriptor heaps' records
set VICTORY_HEAP_SYNC_FIRST=1
set VICTORY_SYNC_IN_PLACE=1
set VICTORY_SPANS_QUICK=1
set VICTORY_SYNC_FINE=1
set VICTORY_HEAP_SYNC_AT_SUBMIT=1
rem Light without the title's ray tracing (F1: LIGHT ESTIMATE, REFLECTION ESTIMATE, FOG CAP),
rem early depth test, two passes left out
set VICTORY_AMBIENT=0.8
set VICTORY_AMBIENT_AIR=1.5
set VICTORY_AMBIENT_SPECULAR=1
rem Reflections that miss take the light estimate along the scene's depth, which the light's
rem stand-in copies (the title's reflection rays bind no depth on these PCs, Series S and X).
set VICTORY_AMBIENT_SPECULAR_DEPTH=copy
rem Every ray misses, and the passes that only serve rays are left out (VI-BR-PORT): without the
rem title's ray structures, lights' shadow rays hit leftovers and faces turned black but for the
rem eyes. Part of the shader translation: the first run after it translates again.
set VICTORY_RT_MISS=1
set VICTORY_EARLY_DEPTH=1
set VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298
set VICTORY_PIPELINE_BOOK=1
rem Memory, measured 2026-11-28 on this RTX 4060 Laptop (Series S, DLSS Quality, 2x frame
rem generation, four runs each): the same fps and picture, some 0.6 GB less at the peak in every
rem run. The card's room kept for render targets is 1600 MB, not 3072: it is given up once the
rem targets take half of it and have stopped growing for 20 s, and in the Series S profile they
rem take some 1240 MB, under half of 3072, so it kept 1831 MB from the textures all along
rem (VI-BR-PORT keeps 1600 MB on 8 GB cards). The others give memory back: compare slots as each
rem plan lands (Kelvaroq's patch 0023), and skornuta's memory stack, on in the fork's own
rem launcher since 63b902fe (unused texture slots, old allocators, small buffers packed).
set VICTORY_CARD_ROOM_FOR_TARGETS_MB=1600
set VICTORY_RECYCLE_COMPARE_SLOTS=1
set VICTORY_SLOT_EVICT=1
set VICTORY_ALLOCATOR_TRIM=1
set VICTORY_BUDGET_PACK=1
rem Big copies in the card's memory compared only where written lately, before a send and in a
rem sweep (trustno1-coder/VIctory-NVIDIA's lazy compare, on in its own launcher since 2026-11-30).
rem Measured on this RTX 4060 Laptop (Series S, DLSS Quality, 2x frame generation): 17.5 -> 20.2-21.0
rem fps rendered, 22,000 -> 5,100 pieces compared a frame, the same picture. 0 turns it off.
set VICTORY_LAZY_COMPARE_MB=64

rem DLSS Quality and 2x frame generation unless the F1 menu or nodlss says otherwise.
set "DLSSMODE=quality"
set "FGX=2"
set "FPSCAP="
if exist "%MENUFILE%" for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%MENUFILE%") do call :menu "%%A" "%%B"
if defined NODLSS set "DLSSMODE=off"

set "SL=%~dp0nvidia-sdk\Streamline\bin\x64"
if defined VICTORY_STREAMLINE_DIR set "SL=%VICTORY_STREAMLINE_DIR%"
set "HAGS="
for /f "tokens=3" %%A in ('reg query "HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" /v HwSchMode 2^>nul ^| find "HwSchMode"') do set "HAGS=%%A"
set "DLSS=off"
set "FG=off"
set "MENUFG=0"
if /i "%DLSSMODE%"=="off" goto dlssdone
if not exist "%SL%\sl.interposer.dll" set "DLSSMODE=off"
if not exist "%SL%\sl.interposer.dll" goto dlssdone
set VICTORY_DLSS=1
set "VICTORY_DLSS_MODE=%DLSSMODE%"
set "VICTORY_STREAMLINE_DIR=%SL%"
set "DLSS=on, %DLSSMODE%"
if /i not "%HAGS%"=="0x2" goto dlssdone
if "%FGX%"=="0" goto dlssdone
set VICTORY_FRAMEGEN=1
set "VICTORY_FRAMEGEN_X=%FGX%"
set VICTORY_TEXTURE_ROOM_PERCENT=80
rem Reflex's low latency mode off (the default since 2026-11-29; 1 turns it on): nothing here
rem calls Reflex's sleep, so the mode only made each present wait for the card. Measured on this
rem RTX 4060 Laptop (Series S, DLSS Quality, 2x): 17.1 -> 19.3 fps rendered, the same picture.
set VICTORY_REFLEX_MODE=0
set "FG=on, %FGX%x"
set "MENUFG=%FGX%"
:dlssdone

rem The F1 menu's frame-rate cap (30 = the title's own, left as it is).
set "MENUFPS=30"
if not defined FPSCAP goto capdone
if "%FPSCAP%"=="30" goto capdone
set /a VICTORY_FRAME_INTERVAL_US=1000000/%FPSCAP%
set "MENUFPS=%FPSCAP%"
:capdone

rem For the F1 menu: where it saves, how it starts this again, what it shows as chosen.
set "VICTORY_MENU_FILE=%MENUFILE%"
set "VICTORY_MENU_PLAY=%~f0"
set "VICTORY_MENU_ARGS='%GAME:'=''%'"
if defined NODLSS set "VICTORY_MENU_ARGS=%VICTORY_MENU_ARGS% nodlss"
set "VICTORY_MENU_CONSOLE=series-s"
set "VICTORY_MENU_RES=1440"
set "VICTORY_MENU_DLSS=%DLSSMODE%"
set "VICTORY_MENU_FRAMEGEN=%MENUFG%"
set "VICTORY_MENU_FG_TYPE=dlss"
set "VICTORY_MENU_FPS=%MENUFPS%"

echo VIctory-NVIDIA-8GB: the Series S profile, for 8 GB RTX cards and about 32 GB of RAM
echo.
echo  - Close other large programs first (browsers, chat): the title needs about 22 GB of RAM.
echo  - Keyboard: Enter = A, Backspace = B, WASD = left stick, arrows = D-pad, Esc = Menu.
echo  - F1 = settings menu (SAVE AND RESTART NOW applies its choices), F3 = statistics panel.
echo  - Closing the window may not end the title: end victory.exe in the Task Manager then.
echo  - DLSS: %DLSS%. Frame generation: %FG%.
if not exist "%SL%\sl.interposer.dll" echo    DLSS needs NVIDIA's files: run Get-NVIDIA-DLSS.cmd in this folder once.
if exist "%SL%\sl.interposer.dll" if /i not "%HAGS%"=="0x2" echo    Frame generation needs "Hardware-accelerated GPU scheduling" on in Windows, then a restart.
if exist "%MENUFILE%" echo  - F1 menu choices applied from victory-settings.txt.
echo  - Log: %LOG%
echo.
if defined DRYRUN (
  set VICTORY_
  goto :eof
)
if not exist "%LOGDIR%" mkdir "%LOGDIR%"
if defined PRELOAD (
  echo Preloading every shader and pipeline before the title starts. This takes a long while;
  echo stopped, it goes on where it was the next time.
  "%~dp0target\release\victory.exe" preload "%GAMEDIR%"
  echo Preload finished. Starting the title.
  echo.
)
rem The pipelines earlier runs drew with, made before the title (as Project Vice does): seconds
rem when they are made already, a minute or two after a new build. Without it they are made as
rem the world starts, while frame generation starts: the three GPU resets seen there on
rem 2026-11-27/28 came on starts without it, none in 14 world starts with it.
if not defined PRELOAD (
  echo Warming up the shaders and pipelines earlier runs drew with...
  "%~dp0target\release\victory.exe" warm --used
)
"%~dp0target\release\victory.exe" run "%GAME%" --console series-s --execute 2> "%LOG%"
set CODE=%errorlevel%
if not "%CODE%"=="0" echo The title stopped with code %CODE%. See the log above.
if not "%CODE%"=="0" pause
goto :eof

:nogame
echo Which copy of the title? Drag your game_scarlett_master.exe onto PLAY_8GB.cmd, or make a
echo shortcut to PLAY_8GB.cmd with the path of that file as its argument (README, "About this fork").
pause
goto :eof

:nobuild
echo No target\release\victory.exe here. Build it first, in this folder:
echo   cargo build --release --locked -p victory
pause
goto :eof

rem An earlier start's switch goes, except where your files are.
:clear
for %%K in (VICTORY_CONFIG VICTORY_GAME_DIR VICTORY_CACHE_DIR VICTORY_DATA_DIR VICTORY_STREAMLINE_DIR VICTORY_FIDELITYFX_DIR) do if /i "%~1"=="%%K" goto :eof
set "%~1="
goto :eof

rem One line of victory-settings.txt: the menu's own choices to the options, switches set as
rem saved (an empty value unsets one), anything else left out.
:menu
set "K=%~1"
set "V=%~2"
if /i "%K%"=="VICTORY_MENU_DLSS" set "DLSSMODE=%V%"
if /i "%K%"=="VICTORY_MENU_FRAMEGEN" set "FGX=%V%"
if /i "%K%"=="VICTORY_MENU_FPS" set "FPSCAP=%V%"
if /i "%K:~0,13%"=="VICTORY_MENU_" goto :eof
if /i not "%K:~0,8%"=="VICTORY_" goto :eof
set "%K%=%V%"
goto :eof
