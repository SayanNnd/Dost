# Goes through the pages of the installer as a user does: a first installation, an update with the Enter key in a larger size, and the uninstaller.
# It keeps a picture of each page in look/. At the end nothing is installed. The computer of GitHub is thrown away after the run.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Name Screen -Namespace Win -MemberDefinition '
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint what, uint a, System.IntPtr b, uint c);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr window);
  [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'
[Win.Screen]::SetProcessDPIAware() | Out-Null
[Win.Screen]::SystemParametersInfoW(0x1043, 0, [IntPtr]1, 0) | Out-Null # The computer of GitHub has no animations, and the birds hop only with them.
New-Item -ItemType Directory -Force look | Out-Null
$setup = (Get-Item dist\Dost-Setup-*.exe).FullName
$folder = "$env:LOCALAPPDATA\Dost"

function Save-Look($name) {
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = [Drawing.Bitmap]::new($area.Width, $area.Height)
  $pen = [Drawing.Graphics]::FromImage($picture)
  $pen.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $picture.Save("$PWD\look\$name.png")
  $pen.Dispose(); $picture.Dispose()
}
# A button of any window by its words, as a screen reader finds it.
function Find-Button($words, $seconds = 30) {
  $is = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $words)
  $button = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
  $both = [Windows.Automation.AndCondition]::new($is, $button)
  $windows = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty, '#32770')
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    foreach ($window in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $windows)) {
      $found = $window.FindFirst('Descendants', $both)
      if ($found) {
        $script:setupWindow = [IntPtr]$window.Current.NativeWindowHandle
        [Win.Screen]::SetForegroundWindow($setupWindow) | Out-Null
        return $found
      }
    }
    Start-Sleep -Milliseconds 200
  }
  Save-Look "no $words"
  throw "There is no button '$words'"
}
function Push-Button($button) { $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
function Wait-Until($what, $seconds, $test) {
  $end = (Get-Date).AddSeconds($seconds)
  while (!(& $test)) { if ((Get-Date) -gt $end) { Save-Look "no $what"; throw "$what did not happen" }; Start-Sleep -Milliseconds 200 }
}

# The keys go to the window in front. That must be the window of the last button, and not a window of Dost that came later.
function Send-Keys($keys) {
  Wait-Until 'the installer in front' 15 {
    [Win.Screen]::SetForegroundWindow($setupWindow) | Out-Null
    Start-Sleep -Milliseconds 100
    [Win.Screen]::GetForegroundWindow() -eq $setupWindow
  }
  [Windows.Forms.SendKeys]::SendWait($keys)
}
# On a slow computer the window of Dost needs more than ten seconds.
function Wait-Dost {
  Wait-Until 'the window of Dost' 90 { Get-Process Dost -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -NE 0 }
  Start-Sleep 5
}
function Wait-Setup { Wait-Until 'the end of the installer' 10 { !(Get-Process Dost-Setup* -ErrorAction SilentlyContinue) } }

# The Escape key on the first page: nothing happens to the computer.
Start-Process $setup
Find-Button 'Install Dost' | Out-Null
Start-Sleep 1
Send-Keys '{ESC}'
Wait-Setup
if (Test-Path "$folder\Dost.exe") { throw 'The Escape key installed Dost' }

# The first installation, with the mouse. Dost then starts with the welcome tour.
Start-Process $setup
$install = Find-Button 'Install Dost'
Find-Button 'Change the folder' | Out-Null
Start-Sleep 1; Save-Look '1 hello'
Start-Sleep 2; Save-Look '2 hello, later'
if ((Get-FileHash 'look\1 hello.png').Hash -eq (Get-FileHash 'look\2 hello, later.png').Hash) { throw 'The birds do not move' }
Push-Button $install
Start-Sleep -Milliseconds 700; Save-Look '3 progress'
$start = Find-Button 'Start Dost' 90
Start-Sleep 1; Save-Look '4 end'
Send-Keys '{TAB}'; Start-Sleep -Milliseconds 500; Save-Look '5 end, the keyboard on Later'
Push-Button $start
Wait-Until 'Dost starts' 30 { Get-Process Dost -ErrorAction SilentlyContinue }
Wait-Until 'the shortcut on the desktop' 5 { Test-Path "$([Environment]::GetFolderPath('Desktop'))\Dost.lnk" }
Wait-Dost; Save-Look '6 the welcome tour'

# An update with only the keyboard, on a screen with larger letters. Dost still runs, as it does for every user: the installer closes it.
# No question about that or about the old version comes, and "Later" starts nothing.
$env:DOST_SETUP_DPI = '120'
Start-Process $setup
Find-Button 'Update Dost' | Out-Null
Start-Sleep 1; Save-Look '7 update'
Send-Keys '{ENTER}'
Find-Button 'Later' 90 | Out-Null
Start-Sleep 1; Save-Look '8 update, end'
Send-Keys '{TAB}{ENTER}'
Wait-Setup
if (Get-Process Dost -ErrorAction SilentlyContinue) { throw 'Later started Dost' }
$env:DOST_SETUP_DPI = ''

# The X of the window on the last page.
Start-Process $setup
Push-Button (Find-Button 'Update Dost')
$later = Find-Button 'Later' 90
$bar = [Windows.Automation.TreeWalker]::ControlViewWalker
while ($later.Current.ClassName -ne '#32770' -or $bar.GetParent($later) -ne [Windows.Automation.AutomationElement]::RootElement) { $later = $bar.GetParent($later) }
$later.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
Wait-Setup

# The uninstaller has the focus on "Stay", so the Enter key removes nothing.
Start-Process "$folder\uninstall.exe"
Find-Button 'Remove Dost' | Out-Null
Start-Sleep 1; Save-Look '9 uninstall'
Send-Keys '{ENTER}'
Start-Sleep 3
if (!(Test-Path "$folder\Dost.exe")) { throw 'The Enter key removed Dost' }
# Windows does not let the uninstaller close Dost: it says so, removes nothing, and still has a button that closes it.
$env:DOST_SETUP_STUCK = '1'
Start-Process "$folder\uninstall.exe"
Push-Button (Find-Button 'Remove Dost')
$cancel = Find-Button 'Cancel'
Start-Sleep 1; Save-Look '10 uninstall, Dost does not close'
Push-Button $cancel
$close = Find-Button 'Close'
Wait-Until 'the button after a stop' 10 { $close.Current.IsEnabled }
Start-Sleep 1; Save-Look '11 uninstall, nothing removed'
Push-Button $close
Start-Sleep 2
if (!(Test-Path "$folder\Dost.exe")) { throw 'The stop removed Dost' }
if (Get-Process | Where-Object Name -Match '^(uninstall|Un(_.*)?)$') { throw 'The uninstaller did not close' }
$env:DOST_SETUP_STUCK = ''

# Now as a user removes it: with the command that Windows Settings uses, and while Dost runs. The uninstaller closes it without a question.
Start-Process "$folder\Dost.exe"
Wait-Dost
$command = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Dost').UninstallString
Start-Process $command.Trim('"')
Push-Button (Find-Button 'Remove Dost')
Wait-Until 'Dost is gone' 30 { !(Test-Path "$folder\Dost.exe") }
$close = Find-Button 'Close'
Wait-Until 'the end of the uninstaller' 20 { $close.Current.IsEnabled }
Save-Look '12 uninstall, end'
Push-Button $close
Start-Sleep 2
if (Test-Path "$([Environment]::GetFolderPath('Desktop'))\Dost.lnk") { throw 'The shortcut stayed' }
if (Get-Process Dost -ErrorAction SilentlyContinue) { throw 'Dost still runs' }
if (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Dost') { throw 'Windows still lists Dost' }
'All pages work.'
