// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::Value;

use crate::api::{self, Api};

macro_rules! operations {
    ($($name:ident => $query:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Operation {
            $($name,)*
            Avatar,
            InspectExtensionFile,
        }

        pub async fn request(api: &Api, operation: Operation, variables: Value) -> Result<Value, api::Error> {
            match operation {
                $(Operation::$name => api.request_data::<api::$query, Value>(api::variables(variables)?).await,)*
                Operation::Avatar => api.avatar(variables["userId"].as_i64(), variables["reset"] == true)
                    .await.map(|_| serde_json::json!({})),
                Operation::InspectExtensionFile => api.inspect_extension().await
                    .map(|package| serde_json::json!({"inspectExtension": package})),
            }
        }
    };
}

operations! {
    Libraries => SettingsLibraries,
    Settings => SettingsSettings,
    Scan => SettingsScan,
    AddLibrary => SettingsAddLibrary,
    UpdateLibrary => SettingsUpdateLibrary,
    RemoveLibrary => SettingsRemoveLibrary,
    Folders => SettingsFolders,
    Passkeys => SettingsPasskeys,
    DeletePasskey => SettingsDeletePasskey,
    ChangePassword => SettingsChangePassword,
    MyEmail => SettingsMyEmail,
    SetEmail => SettingsSetEmail,
    SendTestEmail => SettingsSendTestEmail,
    ReplaceConfig => SettingsReplaceConfig,
    SkippedFiles => SettingsSkippedFiles,
    SaveSection => SettingsSaveSection,
    SettingsEngine => SettingsSettingsEngine,
    AddSource => SettingsAddSource,
    UpdateSource => SettingsUpdateSource,
    RemoveSource => SettingsRemoveSource,
    DetectSource => SettingsDetectSource,
    AddProfile => SettingsAddProfile,
    UpdateProfile => SettingsUpdateProfile,
    RemoveProfile => SettingsRemoveProfile,
    RenameSuggestions => SettingsRenameSuggestions,
    FileHistory => SettingsFileHistory,
    RefreshRenameSuggestions => SettingsRefreshRenameSuggestions,
    ApplyRenames => SettingsApplyRenames,
    DismissRenames => SettingsDismissRenames,
    UndoFileChanges => SettingsUndoFileChanges,
    ClipStorage => SettingsClipStorage,
    DropClipRenders => SettingsDropClipRenders,
    UnpublishClip => SettingsUnpublishClip,
    AdminDeleteClip => SettingsAdminDeleteClip,
    AppPasswords => SettingsAppPasswords,
    CreateAppPassword => SettingsCreateAppPassword,
    DeleteAppPassword => SettingsDeleteAppPassword,
    Users => SettingsUsers,
    PermissionDefaults => SettingsPermissionDefaults,
    SetPermissionDefaults => SettingsSetPermissionDefaults,
    UpdateUser => SettingsUpdateUser,
    DeleteUser => SettingsDeleteUser,
    CreateUser => SettingsCreateUser,
    Invites => SettingsInvites,
    CreateInvite => SettingsCreateInvite,
    RevokeInvite => SettingsRevokeInvite,
    ColorSchemes => SettingsColorSchemes,
    AppearanceSettings => SettingsAppearanceSettings,
    ServerAppearance => SettingsServerAppearance,
    SetAppearance => SettingsSetAppearance,
    SetServerAppearance => SettingsSetServerAppearance,
    SaveScheme => SettingsSaveScheme,
    ForkScheme => SettingsForkScheme,
    ImportScheme => SettingsImportScheme,
    DeleteScheme => SettingsDeleteScheme,
    PublishScheme => SettingsPublishScheme,
    ExtensionContributions => SettingsExtensionContributions,
    ExtensionView => SettingsExtensionView,
    ExtensionAction => SettingsExtensionAction,
    ExtensionSettings => SettingsExtensionSettings,
    SaveExtensionSettings => SettingsSaveExtensionSettings,
    NotificationChannels => SettingsNotificationChannels,
    SaveNotificationChannel => SettingsSaveNotificationChannel,
    RemoveNotificationChannel => SettingsRemoveNotificationChannel,
    InstalledExtensions => SettingsInstalledExtensions,
    InstalledExtension => SettingsInstalledExtension,
    InspectExtension => SettingsInspectExtension,
    InstallExtension => SettingsInstallExtension,
    UninstallExtension => SettingsUninstallExtension,
    RemoveExtensionData => SettingsRemoveExtensionData,
    SetExtensionEnabled => SettingsSetExtensionEnabled,
    RetryExtensionCall => SettingsRetryExtensionCall,
    PinExtensionKey => SettingsPinExtensionKey,
    UnpinExtensionKey => SettingsUnpinExtensionKey,
}
