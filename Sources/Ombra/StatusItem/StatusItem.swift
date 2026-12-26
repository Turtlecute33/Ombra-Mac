import AppKit
import OmbraKit

/// The icon in the menu bar (UI 5.1). It is there from the start to the end of the app.
final class StatusItem {
    private struct Look: Equatable {
        var icon: MoonIcon
        /// For VoiceOver and the tooltip.
        var label: String
    }

    let menu: StatusMenu
    private let app: AppModel
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private var look: Look?
    /// The movement that runs now, and the shape that it shows.
    private var movement: (moon: Moon, task: Task<Void, Never>)?
    private var moving = MoonIcon.Shape.crescent

    init(app: AppModel, navigator: Navigator, open: @escaping () -> Void, quit: @escaping () -> Void) {
        self.app = app
        menu = StatusMenu(app: app, navigator: navigator, open: open, quit: quit)
        item.menu = menu.menu
        Task { for await _ in Observations({ (app.wording, app.traffic, app.state?.lock) }) { show() } }
    }

    private func show() {
        let wording = app.wording
        let moon = wording.stillShape == nil ? wording.moon : nil
        if moon != movement?.moon {
            movement?.task.cancel()
            movement = moon.map { moon in
                (moon, Task { [weak self] in
                    await moon.move {
                        self?.moving = $0
                        self?.show()
                    }
                })
            }
        }
        let icon = MoonIcon(shape: wording.stillShape ?? moving, hasMark: wording.hasMark,
                            isUp: app.traffic?.isUpActive == true, isDown: app.traffic?.isDownActive == true)
        let new = Look(icon: icon, label: wording.iconLabel(LockText(app.state)))
        guard new != look else { return }
        look = new
        item.button?.image = icon.image(label: new.label)
        item.button?.toolTip = new.label
    }
}
