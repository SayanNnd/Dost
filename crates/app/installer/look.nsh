; The look of the installer: full pages in the colours of the birds, in place of the grey pages of Windows.
;
; Tauri includes this file directly after MUI2.nsh (`installerHooks` in tauri.conf.json), so it can replace the macros of the pages.
; The parts that do the work stay as they are in Tauri: the installation itself, the silent (/S), passive (/P) and update modes, and the shortcuts.
; The pictures come from preview/installer.html. They are twice as large as on a normal screen. Places and sizes here are for a normal screen.

!include LogicLib.nsh
!include nsDialogs.nsh
!include WinMessages.nsh

!define DOST_WIDTH 720
!define DOST_HEIGHT 480
!define DOST_INK "141414"
!define DOST_GREEN "5FAE7B"
!define DOST_ROSE "F08FA8"
!define DOST_PINK "FF7FAE"
!define DOST_SAND "F5E6D0"
!define DOST_HELLOS 8
!define DOST_BIRDS 6

!define MUI_UNICON "${TAURIDIR}\icons\icon.ico"
!define MUI_CUSTOMFUNCTION_GUIINIT DostWindow
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.DostWindow

Var DostDpi
Var DostDialog
Var DostFont
Var DostGdi     ; GDI+ draws the pictures in the right size.
Var DostPicture ; The answer of DostDraw.
Var DostHello
Var DostHellos
Var DostBird
Var DostFlock
Var DostTick
Var DostBefore  ; The version that is already on this computer.
Var DostWhere
Var DostDesktop
Var DostYes     ; The large button of a page, and the small one.
Var DostNo
Var DostChoice  ; Which of the two the user pressed.
Var DostMode    ; 1 while an update goes past Tauri's question about the old version.

; Pixels on this screen.
!macro DostPx value out
  IntOp ${out} ${value} * $DostDpi
  IntOp ${out} ${out} / 96
!macroend
!define DostPx "!insertmacro DostPx"

; RRGGBB as Windows wants it: 0xBBGGRR.
!macro DostTurn color out
  Push $9
  StrCpy $9 "${color}" 2
  StrCpy ${out} "${color}" 2 2
  StrCpy $9 "${out}$9"
  StrCpy ${out} "${color}" 2 4
  StrCpy ${out} "0x${out}$9"
  Pop $9
!macroend
!define DostTurn "!insertmacro DostTurn"

; A part of a picture as a bitmap in the size of this screen: ${DostDraw} file x y width height wash. The bitmap is in $DostPicture.
!macro DostDraw un file x y w h wash
  Push "0xFF${wash}"
  Push ${h}
  Push ${w}
  Push ${y}
  Push ${x}
  Push "$PLUGINSDIR\${file}.png"
  Call ${un}DostDraw
!macroend

; A picture on a page. The first one that is made is on top.
!macro DostImage un file x y w h sx sy wash words out
  ${DostPx} ${x} $R1
  ${DostPx} ${y} $R2
  ${DostPx} ${w} $R3
  ${DostPx} ${h} $R4
  !insertmacro DostDraw "${un}" ${file} ${sx} ${sy} ${w} ${h} ${wash}
  nsDialogs::CreateControl STATIC ${DEFAULT_STYLES}|${SS_BITMAP} 0 $R1 $R2 $R3 $R4 "${words}"
  Pop ${out}
  SendMessage ${out} ${STM_SETIMAGE} ${IMAGE_BITMAP} $DostPicture
!macroend

; A real button with a picture on it, so the keyboard and screen readers know it. A region cuts away the grey edge that Windows draws.
!macro DostButton un file x y w h wash words click out
  ${DostPx} ${x} $R1
  ${DostPx} ${y} $R2
  ${DostPx} ${w} $R3
  ${DostPx} ${h} $R4
  !insertmacro DostDraw "${un}" ${file} 0 0 ${w} ${h} ${wash}
  nsDialogs::CreateControl BUTTON ${DEFAULT_STYLES}|${WS_TABSTOP}|${BS_BITMAP} 0 $R1 $R2 $R3 $R4 "${words}"
  Pop ${out}
  System::Call 'uxtheme::SetWindowTheme(p ${out}, w " ", w " ")'
  SendMessage ${out} ${BM_SETIMAGE} ${IMAGE_BITMAP} $DostPicture
  ${DostPx} 4 $R1
  IntOp $R3 $R3 - $R1
  IntOp $R4 $R4 - $R1
  System::Call 'gdi32::CreateRectRgn(i R1, i R1, i R3, i R4) p .R5'
  System::Call 'user32::SetWindowRgn(p ${out}, p R5, i 1)'
  ${NSD_OnClick} ${out} ${click}
!macroend

; Colours and letters for a control of Windows, and a new place for it.
!macro DostPlace control x y w h wash
  ${DostPx} ${x} $R1
  ${DostPx} ${y} $R2
  ${DostPx} ${w} $R3
  ${DostPx} ${h} $R4
  System::Call 'user32::SetWindowPos(p ${control}, p 0, i R1, i R2, i R3, i R4, i 0x10)'
  SetCtlColors ${control} ${DOST_INK} ${wash}
  SendMessage ${control} ${WM_SETFONT} $DostFont 1
!macroend

!macro DostFunctions un file wash
  ; Runs one time, before the window shows.
  Function ${un}DostWindow
    InitPluginsDir
    Call ${un}DostFiles
    System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .s'
    Pop $DostDpi
    ; Windows before version 1607 has no answer.
    ${If} $DostDpi == "error"
    ${OrIf} $DostDpi < 96
      StrCpy $DostDpi 96
    ${EndIf}
    ; Only the tests of the look use this.
    ReadEnvStr $R0 DOST_SETUP_DPI
    ${If} $R0 >= 96
      StrCpy $DostDpi $R0
    ${EndIf}
    ${DostPx} -14 $R0
    System::Call 'gdi32::CreateFontW(i R0, i 0, i 0, i 0, i 400, i 0, i 0, i 0, i 1, i 0, i 0, i 5, i 0, w "Segoe UI") p .s'
    Pop $DostFont
    System::Call '*(i 1, p 0, i 0, i 0) p .R0'
    System::Call 'gdiplus::GdiplusStartup(*p .R1, p R0, p 0) i .s'
    Pop $DostGdi
    System::Free $R0

    ; The window gets the size of the pictures, in the middle of the screen. $R2 and $R3 are the size with the frame.
    ${DostPx} ${DOST_WIDTH} $R2
    ${DostPx} ${DOST_HEIGHT} $R3
    System::Call 'user32::GetWindowLongW(p $HWNDPARENT, i -16) i .R4'
    System::Call 'user32::GetWindowLongW(p $HWNDPARENT, i -20) i .R5'
    System::Call '*(i 0, i 0, i R2, i R3) p .R0'
    System::Call 'user32::AdjustWindowRectEx(p R0, i R4, i 0, i R5)'
    System::Call '*$R0(i .R4, i .R5, i .R6, i .R7)'
    IntOp $R6 $R6 - $R4
    IntOp $R7 $R7 - $R5
    System::Call 'user32::SystemParametersInfoW(i 0x30, i 0, p R0, i 0)' ; The screen without the taskbar.
    System::Call '*$R0(i .R1, i .R4, i .R5, i .R8)'
    System::Free $R0
    IntOp $R1 $R1 + $R5
    IntOp $R1 $R1 - $R6
    IntOp $R1 $R1 / 2
    IntOp $R4 $R4 + $R8
    IntOp $R4 $R4 - $R7
    IntOp $R4 $R4 / 2
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i R1, i R4, i R6, i R7, i 0x14)'

    ; Each page takes its place from one of these two.
    GetDlgItem $R0 $HWNDPARENT 1018
    System::Call 'user32::SetWindowPos(p R0, p 0, i 0, i 0, i R2, i R3, i 0x14)'
    GetDlgItem $R0 $HWNDPARENT 1044
    System::Call 'user32::SetWindowPos(p R0, p 0, i 0, i 0, i R2, i R3, i 0x14)'
  FunctionEnd

  ; Hides the parts of the normal window. Each page needs this, because Windows shows some of them again. The colour is on the stack.
  Function ${un}DostFrame
    Exch $R0
    Push $R1
    ; Windows 11 can give the bar with the title the same colour. It wants blue, green, red.
    ${DostTurn} $R0 $R1
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i R1, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i 0x141414, i 4)'
    !insertmacro DostHide 1
    !insertmacro DostHide 2
    !insertmacro DostHide 3
    !insertmacro DostHide 1028
    !insertmacro DostHide 1256
    !insertmacro DostHide 1034
    !insertmacro DostHide 1035
    !insertmacro DostHide 1036
    !insertmacro DostHide 1037
    !insertmacro DostHide 1038
    !insertmacro DostHide 1039
    !insertmacro DostHide 1045
    !insertmacro DostHide 1046
    Pop $R1
    Pop $R0
  FunctionEnd

  ; Takes from the stack: file, x, y, width, height (all for a normal screen) and the colour behind it.
  Function ${un}DostDraw
    Exch $0 ; file
    Exch
    Exch $1 ; x
    Exch 2
    Exch $2 ; y
    Exch 3
    Exch $3 ; width
    Exch 4
    Exch $4 ; height
    Exch 5
    Exch $5 ; colour
    Push $6
    Push $7
    Push $8
    Push $9
    StrCpy $DostPicture 0
    ${DostPx} $3 $6
    ${DostPx} $4 $7
    IntOp $1 $1 * 2
    IntOp $2 $2 * 2
    IntOp $3 $3 * 2
    IntOp $4 $4 * 2
    System::Call 'gdiplus::GdipCreateBitmapFromFile(w r0, *p .r8)'
    System::Call 'gdiplus::GdipCreateBitmapFromScan0(i r6, i r7, i 0, i 0x22009, p 0, *p .r9)'
    System::Call 'gdiplus::GdipGetImageGraphicsContext(p r9, *p .r0)'
    System::Call 'gdiplus::GdipGraphicsClear(p r0, i r5)'
    System::Call 'gdiplus::GdipSetInterpolationMode(p r0, i 7)' ; High quality.
    System::Call 'gdiplus::GdipSetPixelOffsetMode(p r0, i 2)'
    System::Call 'gdiplus::GdipDrawImageRectRectI(p r0, p r8, i 0, i 0, i r6, i r7, i r1, i r2, i r3, i r4, i 2, p 0, p 0, p 0)'
    System::Call 'gdiplus::GdipCreateHBITMAPFromBitmap(p r9, *p .s, i r5)'
    Pop $DostPicture
    System::Call 'gdiplus::GdipDeleteGraphics(p r0)'
    System::Call 'gdiplus::GdipDisposeImage(p r9)'
    System::Call 'gdiplus::GdipDisposeImage(p r8)'
    Pop $9
    Pop $8
    Pop $7
    Pop $6
    Pop $5
    Pop $0
    Pop $1
    Pop $2
    Pop $3
    Pop $4
  FunctionEnd

  Function ${un}DostPressYes
    StrCpy $DostChoice yes
    SendMessage $HWNDPARENT 0x408 1 0 ; The next page.
  FunctionEnd

  Function ${un}DostPressNo
    StrCpy $DostChoice no
    SendMessage $HWNDPARENT 0x408 1 0
  FunctionEnd

  ; The Enter key does not press the button of the page: Windows goes to the next page at once. So look which button has the focus.
  Function ${un}DostChosen
    ${If} $DostChoice == ""
      System::Call 'user32::GetFocus() p .R0'
      ${If} $R0 = $DostYes
        StrCpy $DostChoice yes
      ${ElseIf} $R0 = $DostNo
        StrCpy $DostChoice no
      ${EndIf}
    ${EndIf}
  FunctionEnd

  ; The page where Windows shows the progress.
  Function ${un}DostProgress
    Push ${wash}
    Call ${un}DostFrame
    FindWindow $DostDialog "#32770" "" $HWNDPARENT
    !insertmacro DostDraw "${un}" ${file} 0 0 ${DOST_WIDTH} ${DOST_HEIGHT} ${wash}
    ${DostPx} ${DOST_WIDTH} $R1
    ${DostPx} ${DOST_HEIGHT} $R2
    System::Call 'user32::SetWindowPos(p $DostDialog, p 0, i 0, i 0, i R1, i R2, i 0x14)'
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i ${DEFAULT_STYLES}|${SS_BITMAP}, i 0, i 0, i R1, i R2, p $DostDialog, p 0, p 0, p 0) p .R0'
    SendMessage $R0 ${STM_SETIMAGE} ${IMAGE_BITMAP} $DostPicture
    System::Call 'user32::SetWindowPos(p R0, p 1, i 0, i 0, i 0, i 0, i 0x13)' ; Behind the rest.
    GetDlgItem $R0 $DostDialog 1027
    ShowWindow $R0 ${SW_HIDE}
    GetDlgItem $R0 $DostDialog 1016
    ShowWindow $R0 ${SW_HIDE}
    GetDlgItem $R0 $DostDialog 1006
    !insertmacro DostPlace $R0 341 318 340 22 ${wash}
    GetDlgItem $R0 $DostDialog 1004
    System::Call 'uxtheme::SetWindowTheme(p R0, w " ", w " ")'
    !insertmacro DostPlace $R0 338 288 340 24 ${wash}
    SendMessage $R0 0x409 0 0x141414 ; PBM_SETBARCOLOR
    ${DostTurn} ${wash} $R1
    SendMessage $R0 0x2001 0 $R1 ; PBM_SETBKCOLOR
    ; A round bar without the edge of Windows.
    ${DostPx} 3 $R1
    ${DostPx} 337 $R2
    ${DostPx} 21 $R3
    ${DostPx} 18 $R4
    System::Call 'gdi32::CreateRoundRectRgn(i R1, i R1, i R2, i R3, i R4, i R4) p .R5'
    System::Call 'user32::SetWindowRgn(p R0, p R5, i 1)'
  FunctionEnd
!macroend

!macro DostHide id
  GetDlgItem $R1 $HWNDPARENT ${id}
  ShowWindow $R1 ${SW_HIDE}
!macroend

; Shows a button of the normal window at the lower right, with a picture as the other buttons have. The code that
; uninstalls runs this, so it leaves the variables of Tauri as they were.
!macro DostShow id file wash
  Push $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  GetDlgItem $R0 $HWNDPARENT ${id}
  ${DostPx} 594 $R1
  ${DostPx} 430 $R2
  ${DostPx} 96 $R3
  ${DostPx} 40 $R4
  !insertmacro DostDraw "un." ${file} 0 0 96 40 ${wash}
  System::Call 'user32::GetWindowLongW(p R0, i -16) i .R5'
  IntOp $R5 $R5 | ${BS_BITMAP}
  System::Call 'user32::SetWindowLongW(p R0, i -16, i R5)'
  System::Call 'uxtheme::SetWindowTheme(p R0, w " ", w " ")'
  SendMessage $R0 ${BM_SETIMAGE} ${IMAGE_BITMAP} $DostPicture
  System::Call 'user32::SetWindowPos(p R0, p 0, i R1, i R2, i R3, i R4, i 0x60)'
  ${DostPx} 4 $R1
  IntOp $R3 $R3 - $R1
  IntOp $R4 $R4 - $R1
  System::Call 'gdi32::CreateRectRgn(i R1, i R1, i R3, i R4) p .R5'
  System::Call 'user32::SetWindowRgn(p R0, p R5, i 1)'
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
!macroend

; A bitmap in a control. The old one goes away.
!macro DostSwap control
  SendMessage ${control} ${STM_SETIMAGE} ${IMAGE_BITMAP} $DostPicture $R0
  System::Call 'gdi32::DeleteObject(p R0)'
!macroend

!macro DostFile name
  File "/oname=$PLUGINSDIR\${name}.png" "${TAURIDIR}\installer\pictures\${name}.png"
!macroend

; ------------------------------------------------------------------ the first page: hello

!macroundef MUI_PAGE_WELCOME
!macro MUI_PAGE_WELCOME
  !insertmacro MUI_PAGE_INIT
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  Page custom DostHelloPage DostHelloEnd

  !insertmacro DostFunctions "" install ${DOST_ROSE}

  Function DostFiles
    !insertmacro DostFile hello
    !insertmacro DostFile hellos
    !insertmacro DostFile birds
    !insertmacro DostFile happy
    !insertmacro DostFile go
    !insertmacro DostFile update
    !insertmacro DostFile change
    !insertmacro DostFile install
    !insertmacro DostFile done
    !insertmacro DostFile start
    !insertmacro DostFile later
  FunctionEnd

  Function DostHelloPage
    ${If} $PassiveMode = 1
      Abort
    ${EndIf}
    Push ${DOST_GREEN}
    Call DostFrame
    StrCpy $DostChoice ""
    nsDialogs::Create 1044
    Pop $DostDialog
    SetCtlColors $DostDialog ${DOST_INK} ${DOST_GREEN}
    StrCpy $DostTick 0

    ReadRegStr $DostBefore SHCTX "${UNINSTKEY}" "UninstallString"
    ${If} $DostBefore == ""
      !insertmacro DostButton "" go 234 222 252 64 ${DOST_GREEN} "Install Dost" DostPressYes $DostYes
      !insertmacro DostButton "" change 594 430 96 40 ${DOST_GREEN} "Change the folder" DostFolder $DostNo
      nsDialogs::CreateControl STATIC ${DEFAULT_STYLES}|0x8000|${SS_NOPREFIX} 0 0 0 10 10 "Goes to $INSTDIR"
    ${Else}
      !insertmacro DostButton "" update 234 222 252 64 ${DOST_GREEN} "Update Dost" DostPressYes $DostYes
      nsDialogs::CreateControl STATIC ${DEFAULT_STYLES}|0x8000|${SS_NOPREFIX} 0 0 0 10 10 "I am here already. Your settings, your key and your tasks stay."
    ${EndIf}
    Pop $DostWhere
    !insertmacro DostPlace $DostWhere 32 440 552 22 ${DOST_GREEN}

    !insertmacro DostImage "" hellos 0 32 720 120 0 0 ${DOST_GREEN} "Namaste!" $DostHello
    !insertmacro DostFlock birds 284 ${DOST_GREEN}
    !insertmacro DostImage "" hello 0 0 ${DOST_WIDTH} ${DOST_HEIGHT} 0 0 ${DOST_GREEN} "I am Dost. Tell me what you need, in your own language, and I do it on your computer." $R7
    ${NSD_SetFocus} $DostYes
    ; Not when the user turned the animations of Windows off.
    System::Call 'user32::SystemParametersInfoW(i 0x1042, i 0, *i .R0, i 0)'
    ${If} $R0 <> 0
      ${NSD_CreateTimer} DostHop 240
    ${EndIf}
    nsDialogs::Show
    ${NSD_KillTimer} DostHop
  FunctionEnd

  ; Over an older Dost, Tauri asks in a grey page if it must uninstall that one first. An update does not need that, and it keeps the settings.
  ; In the passive update mode this page gives the same answer by itself, so the page of the progress is the next one that shows.
  Function DostHelloEnd
    Call DostChosen
    ${If} $DostChoice == "no" ; The Enter key on "Change".
      StrCpy $DostChoice ""
      Call DostFolder
      Abort
    ${EndIf}
    ${If} $DostBefore != ""
    ${AndIf} $UpdateMode <> 1
      StrCpy $DostMode 1
      StrCpy $PassiveMode 1
      StrCpy $UpdateMode 1
    ${EndIf}
  FunctionEnd

  Function DostFolder
    nsDialogs::SelectFolderDialog "Where should Dost live?" "$INSTDIR"
    Pop $R0
    ${If} $R0 != "error"
      ; Always a folder of its own, because the uninstaller deletes it.
      ${GetFileName} $R0 $R1
      ${If} $R1 != "${PRODUCTNAME}"
        StrCpy $R1 $R0 1 -1
        ${If} $R1 == "\"
          StrCpy $R0 $R0 -1
        ${EndIf}
        StrCpy $R0 "$R0\${PRODUCTNAME}"
      ${EndIf}
      StrCpy $INSTDIR $R0
      ${NSD_SetText} $DostWhere "Goes to $INSTDIR"
    ${EndIf}
  FunctionEnd

  ; One bird after the other hops, and each time one lands, the hello is in the next language.
  Function DostHop
    IntOp $0 $DostTick % 2
    IntOp $1 $DostTick / 2
    IntOp $1 $1 % ${DOST_BIRDS}
    IntOp $DostTick $DostTick + 1
    Push $1
    ${If} $0 = 0
      Push 140
    ${Else}
      Push 0
    ${EndIf}
    Call DostOneBird
    IntOp $0 $DostTick % 6
    ${If} $0 = 0
      IntOp $0 $DostTick / 6
      IntOp $0 $0 % ${DOST_HELLOS}
      IntOp $0 $0 * 120
      !insertmacro DostDraw "" hellos 0 $0 720 120 ${DOST_GREEN}
      !insertmacro DostSwap $DostHello
    ${EndIf}
  FunctionEnd

  Function DostOneBird
    Pop $1 ; The line in the picture.
    Pop $0 ; Which bird.
    IntOp $2 $0 * 112
    !insertmacro DostDraw "" $DostFlock $2 $1 112 140 $DostHellos
    IntOp $0 $0 + 1300
    GetDlgItem $DostBird $DostDialog $0
    !insertmacro DostSwap $DostBird
  FunctionEnd
!macroend

; All birds in one line. Each one is a picture of its own, with the number 1300 and up.
!macro DostFlock file y wash
  StrCpy $DostFlock ${file}
  StrCpy $DostHellos ${wash}
  !insertmacro DostOne ${file} 0 24 ${y} ${wash}
  !insertmacro DostOne ${file} 1 136 ${y} ${wash}
  !insertmacro DostOne ${file} 2 248 ${y} ${wash}
  !insertmacro DostOne ${file} 3 360 ${y} ${wash}
  !insertmacro DostOne ${file} 4 472 ${y} ${wash}
  !insertmacro DostOne ${file} 5 584 ${y} ${wash}
!macroend
!macro DostOne file i x y wash
  !define /math DOST_SX ${i} * 112
  !define /math DOST_ID ${i} + 1300
  !insertmacro DostImage "" ${file} ${x} ${y} 112 140 ${DOST_SX} 0 ${wash} "" $R0
  System::Call 'user32::SetWindowLongW(p R0, i -12, i ${DOST_ID})'
  !undef DOST_SX
  !undef DOST_ID
!macroend

; ------------------------------------------------------------------ no page for the folder: the first page shows it

!macroundef MUI_PAGE_DIRECTORY
!macro MUI_PAGE_DIRECTORY
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
!macroend

; ------------------------------------------------------------------ the progress

!macroundef MUI_PAGE_INSTFILES
!macro MUI_PAGE_INSTFILES
  !insertmacro MUI_PAGE_INIT
  InstProgressFlags smooth
  PageEx instfiles
    PageCallbacks DostNormalMode DostInstallPage ""
    Caption " "
  PageExEnd

  Function DostNormalMode
    ${If} $DostMode = 1
      StrCpy $DostMode 0
      StrCpy $PassiveMode 0
      StrCpy $UpdateMode 0
    ${EndIf}
  FunctionEnd

  Function DostInstallPage
    SetAutoClose true ; When something goes wrong, the page stays, and Escape or the X closes it.
    Call DostProgress
  FunctionEnd
!macroend

; ------------------------------------------------------------------ the last page

!macroundef MUI_PAGE_FINISH
!macro MUI_PAGE_FINISH
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  Page custom DostDonePage DostDoneEnd

  Function DostDonePage
    ; Windows keeps the pictures of old icons. This makes it read the new ones after an update.
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
    ${If} $PassiveMode = 1
      Abort
    ${EndIf}
    Push ${DOST_PINK}
    Call DostFrame
    StrCpy $DostChoice ""
    nsDialogs::Create 1044
    Pop $DostDialog
    SetCtlColors $DostDialog ${DOST_INK} ${DOST_PINK}
    StrCpy $DostTick 0
    !insertmacro DostButton "" start 234 206 252 64 ${DOST_PINK} "Start Dost" DostPressYes $DostYes
    !insertmacro DostButton "" later 594 430 96 40 ${DOST_PINK} "Later" DostPressNo $DostNo
    nsDialogs::CreateControl BUTTON ${DEFAULT_STYLES}|${WS_TABSTOP}|${BS_AUTOCHECKBOX} 0 0 0 10 10 "Put me on the desktop too"
    Pop $DostDesktop
    !insertmacro DostPlace $DostDesktop 32 438 300 24 ${DOST_PINK}
    ; An update does not bring back a shortcut that the user deleted.
    ${If} $DostBefore == ""
    ${OrIf} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
      ${NSD_Check} $DostDesktop
    ${EndIf}
    !insertmacro DostFlock happy 282 ${DOST_PINK}
    !insertmacro DostImage "" done 0 0 ${DOST_WIDTH} ${DOST_HEIGHT} 0 0 ${DOST_PINK} "Ho gaya! I live on your computer now." $R7
    ; After an installation Windows ignores Escape and the X without this.
    GetDlgItem $R0 $HWNDPARENT 2
    EnableWindow $R0 1
    System::Call 'user32::GetSystemMenu(p $HWNDPARENT, i 0) p .R0'
    System::Call 'user32::EnableMenuItem(p R0, i 0xF060, i 0)'
    ${NSD_SetFocus} $DostYes
    System::Call 'user32::SystemParametersInfoW(i 0x1042, i 0, *i .R0, i 0)'
    ${If} $R0 <> 0
      ${NSD_CreateTimer} DostDance 260
    ${EndIf}
    nsDialogs::Show
    ${NSD_KillTimer} DostDance
  FunctionEnd

  ; At the end, every second bird is in the air.
  Function DostDance
    IntOp $DostTick $DostTick + 1
    StrCpy $3 0
    ${Do}
      IntOp $4 $DostTick + $3
      IntOp $4 $4 % 2
      IntOp $4 $4 * 140
      Push $3
      Push $4
      Call DostOneBird
      IntOp $3 $3 + 1
    ${LoopUntil} $3 = ${DOST_BIRDS}
  FunctionEnd

  Function DostDoneEnd
    Call DostChosen
    ${NSD_GetState} $DostDesktop $R0
    ${If} $R0 = ${BST_CHECKED}
      Call CreateOrUpdateDesktopShortcut
    ${EndIf}
    ${If} $DostChoice != "no"
      Call RunMainBinary
    ${EndIf}
  FunctionEnd
!macroend

; ------------------------------------------------------------------ the uninstaller

!macroundef MUI_UNPAGE_CONFIRM
!macro MUI_UNPAGE_CONFIRM
  !insertmacro MUI_UNPAGE_INIT
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  !undef MUI_PAGE_CUSTOMFUNCTION_SHOW
  !undef MUI_PAGE_CUSTOMFUNCTION_LEAVE
  UninstPage custom un.DostByePage un.DostByeEnd

  !insertmacro DostFunctions "un." gone ${DOST_SAND}

  Function un.DostFiles
    !insertmacro DostFile bye
    !insertmacro DostFile gone
    !insertmacro DostFile remove
    !insertmacro DostFile stay
    !insertmacro DostFile close
  FunctionEnd

  Function un.DostByePage
    Call un.SkipIfPassive
    Push ${DOST_SAND}
    Call un.DostFrame
    StrCpy $DostChoice ""
    nsDialogs::Create 1044
    Pop $DostDialog
    SetCtlColors $DostDialog ${DOST_INK} ${DOST_SAND}
    Call un.ConfirmShow ; Tauri's checkbox for the data.
    ${NSD_SetText} $DeleteAppDataCheckbox "Forget my settings, key and memory too"
    !insertmacro DostPlace $DeleteAppDataCheckbox 341 290 340 24 ${DOST_SAND}
    !insertmacro DostButton "un." remove 334 326 252 64 ${DOST_SAND} "Remove Dost" un.DostPressYes $DostYes
    !insertmacro DostButton "un." stay 594 430 96 40 ${DOST_SAND} "Stay" un.DostPressNo $DostNo
    !insertmacro DostImage "un." bye 0 0 ${DOST_WIDTH} ${DOST_HEIGHT} 0 0 ${DOST_SAND} "Going already? This removes Dost from your computer. Your own files stay." $R7
    ${NSD_SetFocus} $DostNo
    nsDialogs::Show
  FunctionEnd

  ; Only a clear choice removes something.
  Function un.DostByeEnd
    Call un.DostChosen
    ${If} $DostChoice == "yes"
      Call un.ConfirmLeave
    ${Else}
      ${If} $DostChoice == "no"
        SendMessage $HWNDPARENT ${WM_CLOSE} 0 0
      ${EndIf}
      StrCpy $DostChoice ""
      Abort
    ${EndIf}
  FunctionEnd
!macroend

!macroundef MUI_UNPAGE_INSTFILES
!macro MUI_UNPAGE_INSTFILES
  !insertmacro MUI_UNPAGE_INIT
  PageEx un.instfiles
    PageCallbacks "" un.DostRemovePage ""
    Caption " "
  PageExEnd

  Function un.DostRemovePage
    Call un.DostProgress
  FunctionEnd
!macroend

; ------------------------------------------------------------------ a Dost that still runs

; Dost lives in the tray, so it nearly always runs while the user updates or removes it. Tauri then asks "Dost is running! Click OK to kill it"
; in a grey box, and Cancel leaves a page without a button. The user already pressed our button, so this closes Dost without a question.
; It closes only the programs that run from this file: no portable Dost, and no Dost that somebody builds. $0 is 234 when one still runs.
!macro DostQuit
  !insertmacro DostRunning "RmShutdown(p $RestartManagerSession, i ${RmForceShutdown}, p 0) i .r0"
  ; A new session, because the first one still lists the programs that it closed.
  !insertmacro DostRunning "RmGetList(p $RestartManagerSession, *i .r1, *i .r2, p 0, *i .r3) i .r0"
  ; Only the tests of the look use this.
  ReadEnvStr $1 DOST_SETUP_STUCK
  ${If} $1 != ""
    StrCpy $0 234
  ${EndIf}
!macroend
!macro DostRunning ask
  StrCpy $0 0
  !insertmacro RestartManager_StartSession $RestartManagerSession
  ${If} $RestartManagerSession != ""
    !insertmacro RestartManager_RegisterFile $RestartManagerSession "$INSTDIR\${MAINBINARYNAME}.exe"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::${ask}'
    ${EndIf}
    !insertmacro RestartManager_EndSession $RestartManagerSession
  ${EndIf}
!macroend

; Right after another installation, something such as a virus scanner can still hold the new file. The installer waits up to 20 seconds for it.
; Without that, Windows shows a grey box: "Error opening file for writing".
!macro NSIS_HOOK_PREINSTALL
  !insertmacro DostQuit
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $2 0
    ${Do}
      ClearErrors
      FileOpen $1 "$INSTDIR\${MAINBINARYNAME}.exe" a
      ${IfNot} ${Errors}
        FileClose $1
        ${ExitDo}
      ${EndIf}
      Sleep 250
      IntOp $2 $2 + 1
    ${LoopUntil} $2 > 80
    ClearErrors
  ${EndIf}
!macroend

; Without the rights to close Dost, for example when it runs as administrator, the user gets a way out and a button that works.
!macro NSIS_HOOK_PREUNINSTALL
  ${Do}
    !insertmacro DostQuit
    ${If} $0 <> 234
    ${OrIf} ${Silent}
    ${OrIf} $PassiveMode = 1
      ${ExitDo}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "Dost still runs, and Windows does not let me close it. Perhaps it runs as administrator.$\n$\nClick the bird next to the clock with the right button and choose Quit Dost. Then press Retry." IDRETRY dost_again
    GetDlgItem $R0 $HWNDPARENT 2
    ${NSD_SetText} $R0 "Close"
    !insertmacro DostShow 2 close ${DOST_SAND}
    Abort "I am still here. Nothing was removed."
    dost_again:
  ${Loop}
!macroend

; Tauri runs this when everything is gone. The button comes only now, because before that it does nothing.
!macro NSIS_HOOK_POSTUNINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
    !insertmacro DostShow 1 close ${DOST_SAND}
  ${EndIf}
!macroend
