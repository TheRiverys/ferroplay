; Instalador de FerroPlay para el usuario actual, sin permisos de administrador.
; Se genera con scripts\make-installer.ps1, que define Version y Binaries.

#define VideoExts "mp4 m4v mkv webm avi mov wmv asf flv f4v ts m2ts mts mpg mpeg m2v vob ogv ogm 3gp 3g2 mxf rm rmvb divx y4m ivf"
#define AudioExts "mp3 m4a aac flac wav opus ogg wma ac3 eac3 dts thd mka aiff aif ape wv tta mp2 m3u m3u8 pls"

[Setup]
AppId={{6E0D7C6B-1B0F-4E0B-9C53-5A7F0C2E9D41}
AppName=FerroPlay
AppVersion={#Version}
AppVerName=FerroPlay {#Version}
AppPublisher=FerroPlay
VersionInfoVersion={#Version}
DefaultDirName={autopf}\FerroPlay
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
ChangesAssociations=yes
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\ferroplay.exe
UninstallDisplayName=FerroPlay
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=FerroPlay-{#Version}-instalador

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "Crear un acceso directo en el escritorio"; Flags: unchecked

[Files]
Source: "{#Binaries}\ferroplay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Binaries}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Binaries}\bibliotecas-rust.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "licencias\*"; DestDir: "{app}\licencias"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\FerroPlay"; Filename: "{app}\ferroplay.exe"
Name: "{autodesktop}\FerroPlay"; Filename: "{app}\ferroplay.exe"; Tasks: escritorio

[Registry]
; Cómo abre FerroPlay cada clase de archivo.
#sub EmitClass
Root: HKA; Subkey: "Software\Classes\FerroPlay.{#Class}"; ValueType: string; ValueData: "{#Label}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\FerroPlay.{#Class}\DefaultIcon"; ValueType: string; ValueData: "{app}\ferroplay.exe,0"
Root: HKA; Subkey: "Software\Classes\FerroPlay.{#Class}\shell\open"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "FerroPlay"
Root: HKA; Subkey: "Software\Classes\FerroPlay.{#Class}\shell\open\command"; ValueType: string; ValueData: """{app}\ferroplay.exe"" ""%1"""
#endsub
; Lo ofrece en «Abrir con» y en Aplicaciones predeterminadas, sin quitar el programa que ya hubiera.
#sub EmitExt
#expr Ext = Copy(Rest, 1, Pos(" ", Rest) - 1), Rest = Copy(Rest, Pos(" ", Rest) + 1)
Root: HKA; Subkey: "Software\Classes\.{#Ext}"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.{#Ext}\OpenWithProgids"; ValueType: string; ValueName: "FerroPlay.{#Class}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\FerroPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".{#Ext}"; ValueData: "FerroPlay.{#Class}"
#endsub
#define Ext ""
#define Class "Video"
#define Label "Vídeo"
#define Rest VideoExts + " "
#expr EmitClass
#for {0; Len(Rest) > 0; 0} EmitExt
#expr Class = "Audio", Label = "Audio", Rest = AudioExts + " "
#expr EmitClass
#for {0; Len(Rest) > 0; 0} EmitExt
Root: HKA; Subkey: "Software\FerroPlay"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\FerroPlay\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "FerroPlay"
Root: HKA; Subkey: "Software\FerroPlay\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Reproductor de vídeo y audio"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "FerroPlay"; ValueData: "Software\FerroPlay\Capabilities"; Flags: uninsdeletevalue

[Run]
; Windows no permite que un programa se ponga como predeterminado: lo tiene que elegir el usuario.
Filename: "ms-settings:defaultapps?registeredAppUser=FerroPlay"; Description: "Elegir qué archivos se abren con FerroPlay"; Flags: shellexec nowait postinstall skipifsilent
Filename: "{app}\ferroplay.exe"; Description: "Abrir FerroPlay"; Flags: nowait postinstall skipifsilent unchecked

[Code]
{ FerroPlay lanza el instalador con /ACTUALIZAR justo antes de cerrarse. }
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
  if CheckForMutexes('FerroPlayActualizando') then
  begin
    { Ya se encarga otro instalador. }
    Desaparece('FerroPlayActualizando', 60);
    Result := False;
  end
  else
  begin
    CreateMutex('FerroPlayActualizando');
    Result := Desaparece('FerroPlayAbierto', 30);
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

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{userappdata}\FerroPlay');
  if (Step = usPostUninstall) and DirExists(Data) then
    if SuppressibleMsgBox('¿Borrar también los ajustes y el historial de reproducción?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Data, True, True, True);
end;