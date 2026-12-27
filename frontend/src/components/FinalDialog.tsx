import { Button, Checkbox, Link, MessageBar, ProgressBar } from '@fluentui/react-components'
import { useEffect, useRef, useState } from 'react'
import * as Backend from '../api/backend'
import { ProductDialog } from './ProductDialog'

const repository = 'https://github.com/Leovikii/sing-man'

export function FinalDialog({ open, chinese: zh, onClose }: { open: boolean; chinese: boolean; onClose: () => void }) {
  const [confirmed, setConfirmed] = useState(false)
  const [progress, setProgress] = useState<number>()
  const [error, setError] = useState('')
  const cancelRef = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (open) cancelRef.current?.focus({ preventScroll: true })
  }, [open])
  const active = useRef(false)
  const busy = progress !== undefined
  const cleanup = progress === 100
  const cancel = zh ? '取消' : 'Cancel'
  const close = () => {
    if (active.current) {
      if (!cleanup) void Backend.CancelDownload().catch(() => setError(zh ? '无法取消下载' : 'Could not cancel the download'))
      return
    }
    setConfirmed(false)
    setError('')
    onClose()
  }

  const uninstall = async (download: boolean) => {
    if (!confirmed || active.current) return
    active.current = true
    setError('')
    setProgress(download ? 0 : 100)
    try {
      await Backend.Uninstall(download, percent => { if (active.current) setProgress(percent) })
    } catch (reason) {
      active.current = false
      setProgress(undefined)
      const code = reason instanceof Error ? reason.message : ''
      if (code === 'cancelled') { setConfirmed(false); onClose(); return }
      setError(['download', 'release', 'metadata', 'signature', 'verify', 'digest'].includes(code)
        ? zh ? '下载或验签失败。请检查网络后重试。' : 'Download or verification failed. Check your connection and retry.'
        : code === 'cleanup'
          ? zh ? '无法完成清理。请检查代理和自启任务后重试。' : 'Cleanup failed. Check your proxy and startup tasks, then retry.'
          : zh ? '无法启动卸载程序。请检查 WinBox 安装后重试。' : 'Could not start the uninstaller. Check your WinBox installation and retry.')
    }
  }

  const preview = <Link disabled={busy} onClick={() => void Backend.BrowserOpenURL(repository).catch(() => setError(zh ? '无法打开项目主页' : 'Could not open GitHub'))}>
    {zh ? '在 GitHub 上预览' : 'Preview Sing Man on GitHub'}
  </Link>
  const status = cleanup ? (zh ? '正在清理 WinBox…' : 'Removing WinBox…') : (zh ? '正在下载并验证 Sing Man…' : 'Downloading and verifying Sing Man…')
  return <ProductDialog open={open} width="lg" className="final-dialog" busy={cleanup}
    title={zh ? 'WinBox 全面升级为 Sing Man' : 'Sing Man is the new WinBox'}
    closeLabel={zh ? '关闭' : 'Close'} onOpenChange={value => { if (!value) close() }}
    footer={<>
      <Button appearance="primary" disabled={!confirmed || busy} onClick={() => void uninstall(true)}>
        {zh ? '下载 Sing Man 并卸载 WinBox' : 'Download Sing Man and uninstall WinBox'}
      </Button>
      <Button disabled={!confirmed || busy} onClick={() => void uninstall(false)}>{zh ? '仅卸载 WinBox' : 'Uninstall WinBox only'}</Button>
      <Button ref={cancelRef} disabled={cleanup} onClick={close}>{cancel}</Button>
    </>}>
    <p>{zh ? '在 Sing Man 中继续管理 sing-box，还能从订阅中单独导入节点。WinBox 将停止维护，后续更新都在 Sing Man。'
      : 'WinBox support is ending. Keep managing sing-box and import nodes from subscriptions in Sing Man.'}</p>
    <p>{zh ? <>下载 Sing Man 前，先{preview}。已安装？选择“仅卸载 WinBox”。</> : <>{preview} before downloading. Already have it? Choose “Uninstall WinBox only”.</>}</p>
    <p>{zh ? '卸载会永久删除 WinBox 的订阅和配置。请先保存，之后在 Sing Man 中重新创建。'
      : 'Save your profiles and subscriptions first. Uninstalling deletes them permanently.'}</p>
    <Checkbox checked={confirmed} disabled={busy} onChange={(_, data) => setConfirmed(data.checked === true)}
      label={zh ? '我同意删除全部 WinBox 数据' : 'Delete all my WinBox data'} />
    {busy && <div role="status">{status}<ProgressBar aria-label={status} max={100} value={cleanup || !progress ? undefined : progress} /></div>}
    {error && <MessageBar intent="error">{error}</MessageBar>}
  </ProductDialog>
}
