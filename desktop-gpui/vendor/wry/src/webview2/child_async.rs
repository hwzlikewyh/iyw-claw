// Copyright 2020-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use super::*;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Poll, Waker};

type Done<T> = Box<dyn FnOnce(Result<T>) -> windows::core::Result<()>>;
type Browser = crate::WebView;
type Build<'a> = Pin<Box<dyn Future<Output = Result<Browser>> + 'a>>;

// WebView2 的完成回调和 Future 都运行于窗口的 STA 线程。等待时让出应用事件循环。
async fn completion<T: 'static>(start: impl FnOnce(Done<T>) -> Result<()>) -> Result<T> {
  let value = Rc::new(RefCell::new(None));
  let wake: Rc<RefCell<Option<Waker>>> = Rc::default();
  let (result, signal) = (Rc::downgrade(&value), Rc::downgrade(&wake));
  start(Box::new(move |event| {
    if let (Some(result), Some(signal)) = (result.upgrade(), signal.upgrade()) {
      *result.borrow_mut() = Some(event);
      let pending = signal.borrow_mut().take();
      if let Some(waker) = pending {
        waker.wake();
      }
    }
    Ok(())
  }))?;
  poll_fn(move |cx| {
    if let Some(result) = value.borrow_mut().take() {
      return Poll::Ready(result);
    }
    *wake.borrow_mut() = Some(cx.waker().clone());
    Poll::Pending
  })
  .await
}

// 创建过程中父窗口可能先关闭。仅清理本次创建的子窗口，避免句柄复用后误操作其他窗口。
struct PendingChild {
  hwnd: HWND,
  marker: Box<u8>,
}

const BUILD_MARK: PCWSTR = w!("Wry.PendingChild");

impl PendingChild {
  fn new(parent: HWND, attributes: &WebViewAttributes) -> Result<Self> {
    let hwnd = InnerWebView::create_container_hwnd(parent, attributes, true)?;
    let pending = Self {
      hwnd,
      marker: Box::new(0),
    };
    if let Err(error) = unsafe { SetPropW(hwnd, BUILD_MARK, Some(pending.id())) } {
      let _ = unsafe { DestroyWindow(hwnd) };
      return Err(error.into());
    }
    Ok(pending)
  }

  fn id(&self) -> HANDLE {
    HANDLE(std::ptr::from_ref(self.marker.as_ref()).cast_mut().cast())
  }

  fn check(&self) -> Result<()> {
    if unsafe { GetPropW(self.hwnd, BUILD_MARK) } == self.id() {
      Ok(())
    } else {
      Err(Error::Io(std::io::Error::other(
        "WebView parent was closed",
      )))
    }
  }

  fn release(&self) {
    let _ = unsafe { RemovePropW(self.hwnd, BUILD_MARK) };
  }
}

impl Drop for PendingChild {
  fn drop(&mut self) {
    if self.check().is_ok() {
      self.release();
      let _ = unsafe { DestroyWindow(self.hwnd) };
    }
  }
}

impl<'a> crate::WebViewBuilder<'a> {
  /// Starts building a Windows child view without nesting a blocking message pump.
  /// Poll the returned future on the parent window's running STA event loop.
  pub fn build_as_child_async(self, parent: &impl HasWindowHandle) -> Result<Build<'a>> {
    self.error?;
    let RawWindowHandle::Win32(raw) = parent.window_handle()?.as_raw() else {
      return Err(Error::UnsupportedWindowHandle);
    };
    let parent = HWND(raw.hwnd.get() as _);
    let mut attrs = self.attrs;
    let platform = self.platform_specific;
    let visible = std::mem::replace(&mut attrs.visible, false);
    let child = PendingChild::new(parent, &attrs)?;
    Ok(Box::pin(async move {
      let env = match platform.environment.clone() {
        Some(env) => env,
        None => {
          completion(|done| InnerWebView::begin_environment(&attrs, platform.clone(), done)).await?
        }
      };
      child.check()?;
      let color = if attrs.transparent {
        Some((0, 0, 0, 0))
      } else {
        attrs.background_color
      };
      let controller = completion(|done| {
        InnerWebView::begin_controller(
          (child.hwnd, &env),
          (attrs.incognito, color, platform.profile_name.as_deref()),
          done,
        )
      })
      .await?;
      child.check()?;
      let webview = InnerWebView::finish_new(
        (parent, child.hwnd, true),
        (attrs, platform),
        (env, controller),
      )?;
      child.release();
      if visible {
        webview.set_visible(true)?;
      }
      Ok(Browser { webview })
    }))
  }
}
