// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::Value;

use crate::api::{self, Api};

/// Each request the settings make, named as on the web, with the generated query it sends.
macro_rules! operations {
    ($($name:ident => $query:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Operation {
            $($name,)*
            /// Sent as a file upload rather than a query.
            InspectExtensionFile,
            /// Sent as a file upload rather than a query.
            Avatar,
        }

        pub async fn request(api: &Api, operation: Operation, variables: Value) -> Result<Value, api::Error> {
            match operation {
                $(Operation::$name => api.request_data::<api::$query, Value>(api::variables(variables)?).await,)*
                Operation::InspectExtensionFile | Operation::Avatar => {
                    Err(api::Error::message("That's sent as an upload."))
                },
            }
        }
    };
}

operations! {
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
