@echo off
rem Rebuilds "MathForge Playground.html" from the current source code, then opens it.
rem Needs Rust, Node.js and wasm-bindgen (see README). Double-click to run.
cd /d "%~dp0app"
if not exist node_modules (
  echo Installing app dependencies...
  call npm ci || goto :fail
)
call npm run playground || goto :fail
start "" "%~dp0Lemma Playground.html"
exit /b 0
:fail
echo.
echo The build failed - see the messages above.
pause
exit /b 1
