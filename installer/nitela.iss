; Instalador de Nitela para el usuario actual, sin permisos de administrador.
; Se genera con scripts\make-installer.ps1, que define Version y Binaries y deja en Binaries los textos de
; locales\*.json: aquí se usan como {cm:...}.

#define VideoExts "mp4 m4v mkv webm avi mov wmv asf flv f4v ts m2ts mts mpg mpeg m2v vob ogv ogm 3gp 3g2 mxf rm rmvb divx y4m ivf"
#define AudioExts "mp3 m4a aac flac wav opus ogg wma ac3 eac3 dts thd mka aiff aif ape wv tta mp2 m3u m3u8 pls"

[Setup]
AppId={{761C61E6-AB8F-4693-82A0-62390A2A88FA}
AppName=Nitela
AppVersion={#Version}
AppVerName=Nitela {#Version}
AppPublisher=Nitela
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Nitela
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
ChangesAssociations=yes
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\nitela.exe
UninstallDisplayName=Nitela
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Nitela-{#Version}-setup
; Con varios idiomas, solo pregunta si ninguno es el de Windows.
ShowLanguageDialog=auto

#include Binaries + "\languages.iss"

[Tasks]
Name: "escritorio"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Binaries}\nitela.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Binaries}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Binaries}\bibliotecas-rust.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\*"; DestDir: "{app}\licencias"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Nitela"; Filename: "{app}\nitela.exe"
Name: "{autodesktop}\Nitela"; Filename: "{app}\nitela.exe"; Tasks: escritorio

[Registry]
; Cómo abre Nitela cada clase de archivo.
#sub EmitClass
Root: HKA; Subkey: "Software\Classes\Nitela.{#Class}"; ValueType: string; ValueData: "{#Label}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Nitela.{#Class}\DefaultIcon"; ValueType: string; ValueData: "{app}\nitela.exe,0"
Root: HKA; Subkey: "Software\Classes\Nitela.{#Class}\shell\open"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Nitela"
Root: HKA; Subkey: "Software\Classes\Nitela.{#Class}\shell\open\command"; ValueType: string; ValueData: """{app}\nitela.exe"" ""%1"""
#endsub
; Lo ofrece en «Abrir con» y en Aplicaciones predeterminadas, sin quitar el programa que ya hubiera.
#sub EmitExt
#expr Ext = Copy(Rest, 1, Pos(" ", Rest) - 1), Rest = Copy(Rest, Pos(" ", Rest) + 1)
Root: HKA; Subkey: "Software\Classes\.{#Ext}"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.{#Ext}\OpenWithProgids"; ValueType: string; ValueName: "Nitela.{#Class}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Nitela\Capabilities\FileAssociations"; ValueType: string; ValueName: ".{#Ext}"; ValueData: "Nitela.{#Class}"
#endsub
#define Ext ""
#define Class "Video"
#define Label "{cm:video}"
#define Rest VideoExts + " "
#expr EmitClass
#for {0; Len(Rest) > 0; 0} EmitExt
#expr Class = "Audio", Label = "{cm:audio}", Rest = AudioExts + " "
#expr EmitClass
#for {0; Len(Rest) > 0; 0} EmitExt
Root: HKA; Subkey: "Software\Nitela"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Nitela\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Nitela"
Root: HKA; Subkey: "Software\Nitela\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:description}"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Nitela"; ValueData: "Software\Nitela\Capabilities"; Flags: uninsdeletevalue

[Run]
; Windows no permite que un programa se ponga como predeterminado: lo tiene que elegir el usuario.
Filename: "ms-settings:defaultapps?registeredAppUser=Nitela"; Description: "{cm:choose_defaults}"; Flags: shellexec nowait postinstall skipifsilent
Filename: "{app}\nitela.exe"; Description: "{cm:LaunchProgram,Nitela}"; Flags: nowait postinstall skipifsilent unchecked

[Code]
{ Nitela lanza el instalador con /ACTUALIZAR justo antes de cerrarse. }
function Actualizando: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/ACTUALIZAR') = 0 then
      Result := True;
end;

{ Indica si la marca desaparece antes de que pasen esos segundos. }
function Desaparece(Marca: String; Segundos: Integer): Boolean;
var
  I: Integer;
begin
  for I := 1 to Segundos * 10 do
    if CheckForMutexes(Marca) then
      Sleep(100);
  Result := not CheckForMutexes(Marca);
end;

{ Espera a que se cierre y, si se ha vuelto a abrir, lo deja para la próxima vez. }
function InitializeSetup: Boolean;
begin
  Result := True;
  if not Actualizando then
    Exit;
  if CheckForMutexes('NitelaActualizando') then
  begin
    { Ya se encarga otro instalador. }
    Desaparece('NitelaActualizando', 60);
    Result := False;
  end
  else
  begin
    CreateMutex('NitelaActualizando');
    Result := Desaparece('NitelaAbierto', 30);
  end;
end;

{ Vuelve a abrir el programa, también si la actualización ha fallado. }
procedure DeinitializeSetup;
var
  Programa: String;
  Codigo: Integer;
begin
  Programa := ExpandConstant('{param:REABRIR}');
  if Programa <> '' then
    Exec(Programa, '', '', SW_SHOWNORMAL, ewNoWait, Codigo);
end;

{ Nitela se llamaba FerroPlay hasta la versión 0.3.0: lo desinstala y conserva sus ajustes. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Desinstalador, Datos: String;
  Codigo: Integer;
begin
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0D7C6B-1B0F-4E0B-9C53-5A7F0C2E9D41}_is1', 'UninstallString', Desinstalador) then
  begin
    while CheckForMutexes('FerroPlayAbierto') do
      if SuppressibleMsgBox(CustomMessage('close_previous'), mbInformation, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      begin
        Result := CustomMessage('close_previous');
        Exit;
      end;
    Exec(RemoveQuotes(Desinstalador), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Codigo);
  end;
  Datos := ExpandConstant('{userappdata}\');
  if not DirExists(Datos + 'Nitela') then
    RenameFile(Datos + 'FerroPlay', Datos + 'Nitela');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{userappdata}\Nitela');
  if (Step = usPostUninstall) and DirExists(Data) then
    if SuppressibleMsgBox(CustomMessage('delete_data'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Data, True, True, True);
end;