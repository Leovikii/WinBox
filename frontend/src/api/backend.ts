import { Channel, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface ProfileDto {
  id: string
  name: string
  url: string
  path?: string
  updated?: string
  [key: string]: unknown
}

export type HandoffAction = { kind: 'connect'; tunMode: boolean; sysProxy: boolean } | { kind: 'uwp'; selected: string[]; resume?: [boolean, boolean] | null }

export type StartupStatus = 'Detecting' | 'Standby' | 'Net Timeout' | null

export interface InitDataDto {
  elevated: boolean
  permissionPending: boolean
  proxyError: string | null
  autostart: boolean
  handoffAction: HandoffAction | null
  running: boolean
  coreBusy: boolean
  startupStatus: StartupStatus
  coreExists: boolean
  localVersion: string
  tunMode: boolean
  sysProxy: boolean
  profiles: ProfileDto[]
  activeProfile: ProfileDto | null
  mirror: string
  mirrorEnabled: boolean
  autoConnectState: string
  themeMode: string
  accentColor: string
  ipv6Enabled: boolean
  preRelease: boolean
  logLevel: string
  logToFile: boolean
  closeBehavior: string
}

export interface TrafficUpdateDto {
  upload: number
  download: number
}

export interface StateSyncDto {
  tunMode: boolean
  sysProxy: boolean
}

export interface UWPAppDto {
  sid: string
  displayName: string
  packageName: string
  isExempt: boolean
}

export interface ReleaseUpdateDto {
  version: string
  changelog: string
}

export type OverrideName = 'tun' | 'mixed'

type BackendError = {
  code?: string
  message?: string
}

const errorText = (error: unknown): string => {
  if (typeof error === 'string') return error
  if (error && typeof error === 'object') {
    const typed = error as BackendError
    if (typed.code === 'permission_required') return 'permission-required'
    if (typed.code === 'config_missing') return 'config-missing'
    if (typed.message) return typed.message
    if (typed.code) return typed.code
  }
  return 'The requested operation failed'
}

const invokeOrThrow = <T>(command: string, args?: Record<string, unknown>) =>
  invoke<T>(command, args).catch((error: unknown) => {
    throw new Error(errorText(error))
  })

const invokeText = async (command: string, args?: Record<string, unknown>): Promise<string> => {
  try {
    return await invoke<string>(command, args)
  } catch (error) {
    return errorText(error)
  }
}

export const getInitData = () => invokeOrThrow<InitDataDto>('get_init_data')

export const getOverride = (name: OverrideName) =>
  invokeOrThrow<string>('get_override', { name })

export const getDefaultOverride = (name: OverrideName) =>
  invokeOrThrow<string>('get_default_override', { name })

export const saveOverride = (name: OverrideName, content: string) =>
  invokeOrThrow<void>('save_override', { name, content })

export const resetOverride = (name: OverrideName) =>
  invokeOrThrow<void>('reset_override', { name })

export const SaveSettings = (mirror: string, enabled: boolean) =>
  invokeText('save_settings', { mirror, enabled })

export const GetStartOnBoot = () => invokeOrThrow<boolean>('get_start_on_boot')

export const SetStartOnBoot = (enabled: boolean) =>
  invokeOrThrow<boolean>('set_start_on_boot', { enabled })

export const SetAutoConnect = (state: string) =>
  invokeText('set_auto_connect', { state })

export const SaveTheme = (mode: string, accentColor: string) =>
  invokeText('save_theme', { mode, accentColor })

export const SaveMode = (tunMode: boolean, sysProxy: boolean) =>
  invokeText('save_mode', { tunMode, sysProxy })

export const ApplyState = (targetTun: boolean, targetProxy: boolean) =>
  invokeText('apply_state', { targetTun, targetProxy })

export const RestartCore = () => invokeText('restart_core')

export const AddProfile = (id: string, name: string, url: string) =>
  invokeOrThrow<ProfileDto>('add_profile', { id, name, url })

export const DeleteProfile = (id: string) =>
  invokeOrThrow<void>('delete_profile', { id })

export const EditProfile = (id: string, name: string, url: string) =>
  invokeText('edit_profile', { id, name, url })

export const SelectProfile = (id: string) =>
  invokeText('select_profile', { id })

export const UpdateActiveProfile = () =>
  invokeText('update_active_profile')

export const ToggleIPv6 = (enabled: boolean) =>
  invokeText('toggle_ipv6', { enabled })

export const SetPreRelease = (enabled: boolean) =>
  invokeText('set_pre_release', { enabled })

export const SetLogConfig = (level: string, toFile: boolean) =>
  invokeText('set_log_config', { level, toFile })

export const SetCloseBehavior = (behavior: string) =>
  invokeText('set_close_behavior', { behavior })

export const GetAppLog = () => invokeOrThrow<string>('get_app_log')
export const ClearAppLog = () => invokeText('clear_app_log')

export const GetUWPApps = () => invokeOrThrow<UWPAppDto[]>('get_uwp_apps')

export const SetUWPLoopbackExemptions = (selectedSIDs: string[]) =>
  invokeText('set_uwp_loopback_exemptions', { selectedSids: selectedSIDs })

export const CheckUpdate = () => invokeOrThrow<ReleaseUpdateDto>('check_update')

export const UpdateKernel = (mirror: string, expectedVersion: string | null) =>
  invokeOrThrow<string>('update_kernel', { mirror, expectedVersion })


export const getProductVersion = () =>
  invokeOrThrow<string>('get_product_version')

export const OpenDashboard = () =>
  invokeOrThrow<void>('open_dashboard')

export const BrowserOpenURL = (url: string) =>
  invokeOrThrow<void>('open_url', { url })

export const Minimize = () =>
  invokeOrThrow<void>('minimize')

export const MinimizeToTray = () =>
  invokeOrThrow<void>('minimize_to_tray')

export const Quit = () => invoke<void>('quit')
export const FrontendReady = () => invokeOrThrow<{ prompt: boolean; chinese: boolean }>('frontend_ready')

export const Uninstall = (download: boolean, onProgress: (percent: number) => void) => {
  const progress = new Channel<number>()
  progress.onmessage = onProgress
  return invokeOrThrow<void>('uninstall_winbox', { download, progress })
}
export const CancelDownload = () => invokeOrThrow<void>('cancel_sing_man_download')

export const SetWindowTheme = (mode: string) =>
  invokeOrThrow<void>('set_window_theme', { mode })

const listenersByName = new Map<string, Set<() => void>>()
const pendingListenerRegistrations = new Set<Promise<void>>()
const failedListenerRegistrations = new Map<() => void, Error>()

export function EventsOn<T>(
  eventName: string,
  callback: (payload: T) => void,
): () => void {
  let active = true
  let unlisten: UnlistenFn | undefined
  const remove = () => {
    active = false
    failedListenerRegistrations.delete(remove)
    unlisten?.()
    unlisten = undefined
    const listeners = listenersByName.get(eventName)
    listeners?.delete(remove)
    if (listeners?.size === 0) listenersByName.delete(eventName)
  }

  const listeners = listenersByName.get(eventName) ?? new Set<() => void>()
  listeners.add(remove)
  listenersByName.set(eventName, listeners)

  const registration = listen<T>(eventName, (event) => callback(event.payload)).then((listener) => {
    if (!active) {
      listener()
      return
    }
    unlisten = listener
  }).catch((error: unknown) => {
    if (active) failedListenerRegistrations.set(remove, new Error(`Could not listen for ${eventName}: ${errorText(error)}`))
  })
  pendingListenerRegistrations.add(registration)
  void registration.then(() => pendingListenerRegistrations.delete(registration))

  return remove
}

export async function waitForEventsReady(): Promise<void> {
  while (pendingListenerRegistrations.size > 0) {
    await Promise.all([...pendingListenerRegistrations])
  }
  const failure = failedListenerRegistrations.values().next().value
  if (failure) throw failure
}

export const Authorize = (selected?: string[]) => invokeOrThrow<void>('authorize', { selected: selected ?? null })
export const ContinueHandoff = () => invokeOrThrow<void>('continue_handoff')
