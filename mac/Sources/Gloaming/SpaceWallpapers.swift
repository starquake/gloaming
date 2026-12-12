import AppKit

// The public way to set a wallpaper (NSWorkspace) reaches only the Space
// that shows. macOS itself sets the wallpaper of any Space through the
// client of its wallpaper agent, a class in a private framework:
//
//   WPSWallpaperServicesClient (WallpaperServices.framework)
//     -imageURLForSpace:displayID:error:
//     -setImageURL:forSpace:displayID:options:error:
//
// A Space is named by its UUID, as the settings of Mission Control list
// it. Apple does not document any of this, so it is looked up when the
// application runs and used only when it is there in exactly this shape;
// otherwise nothing happens here, and a Space gets the picture the public
// way when it comes up.
@MainActor
enum SpaceWallpapers {
    private typealias Get = @convention(c) (
        AnyObject, Selector, NSString, UInt32, AutoreleasingUnsafeMutablePointer<NSError?>?
    ) -> NSURL?
    private typealias Set = @convention(c) (
        AnyObject, Selector, NSURL, NSString, UInt32, UInt64, AutoreleasingUnsafeMutablePointer<NSError?>?
    ) -> ObjCBool

    private static let getter = NSSelectorFromString("imageURLForSpace:displayID:error:")
    private static let setter = NSSelectorFromString("setImageURL:forSpace:displayID:options:error:")
    /// What the two methods must look like to the Objective-C runtime.
    private static let getterTypes = "@36@0:8@16I24^@28"
    /// BOOL is a `bool` on Apple silicon and a `signed char` on Intel.
    private static let setterTypes = ["B52@0:8@16@24I32Q36^@44", "c52@0:8@16@24I32Q36^@44"]
    /// What this run gave each Space of each screen. The agent's own
    /// answer is not enough to go by: for a Space it has nothing for, it
    /// answers with the picture of another.
    private static var given: [String: URL] = [:]

    /// The client, when this macOS has it as this code knows it.
    private static let client: NSObject? = {
        let framework = "/System/Library/PrivateFrameworks/WallpaperServices.framework/WallpaperServices"
        guard dlopen(framework, RTLD_NOW) != nil,
            let found = NSClassFromString("WPSWallpaperServicesClient") as? NSObject.Type,
            types(of: getter, in: found) == getterTypes, types(of: setter, in: found).map(setterTypes.contains) == true
        else { return nil }
        return found.init()
    }()

    private static func types(of selector: Selector, in found: AnyClass) -> String? {
        guard let method = class_getInstanceMethod(found, selector),
            let encoding = method_getTypeEncoding(method)
        else { return nil }
        return String(cString: encoding)
    }

    /// The desktops (not the full-screen applications) each screen has
    /// besides the one that shows, from the settings of Mission Control.
    /// By the number of the screen.
    private static func spaces(of screens: [UInt32]) -> [(space: String, screen: UInt32)] {
        let domain = "com.apple.spaces" as CFString
        CFPreferencesAppSynchronize(domain)
        let value = CFPreferencesCopyAppValue("SpacesDisplayConfiguration" as CFString, domain)
        guard let top = value as? [String: Any], let data = top["Management Data"] as? [String: Any],
            let monitors = data["Monitors"] as? [[String: Any]]
        else { return [] }
        // With "Displays have separate Spaces" off, a Space is on every
        // screen at once.
        let spanning = CFPreferencesCopyAppValue("spans-displays" as CFString, domain) as? Bool ?? false
        var names: [String: UInt32] = [:]
        for screen in screens {
            guard let uuid = CGDisplayCreateUUIDFromDisplayID(screen)?.takeRetainedValue(),
                let name = CFUUIDCreateString(nil, uuid) as String?
            else { continue }
            names[name] = screen
        }
        var found: [(String, UInt32)] = []
        for monitor in monitors {
            guard let list = monitor["Spaces"] as? [[String: Any]],
                let name = monitor["Display Identifier"] as? String
            else { continue }
            let own = name == "Main" ? CGMainDisplayID() : names[name]
            let on = spanning ? screens : [own].compactMap { $0 }.filter(screens.contains)
            // The Space that shows was given its picture the public way.
            let showing = (monitor["Current Space"] as? [String: Any])?["uuid"] as? String
            for space in list {
                guard let uuid = space["uuid"] as? String, (space["type"] as? Int) == 0,
                    uuid != showing
                else { continue }
                found += on.map { (uuid, $0) }
            }
        }
        return found
    }

    /// Gives every Space of the screens that does not show its screen's
    /// picture; a Space that has it already is left alone. Returns how many Spaces were given
    /// one, or nil when this macOS does not offer the way to do it.
    static func put(_ pictures: [UInt32: URL]) -> Int? {
        guard let client, let get = client.method(for: getter), let set = client.method(for: setter)
        else { return nil }
        let read = unsafeBitCast(get, to: Get.self)
        let write = unsafeBitCast(set, to: Set.self)
        var count = 0
        for (space, screen) in spaces(of: Array(pictures.keys)) {
            guard let picture = pictures[screen] else { continue }
            let key = "\(space)|\(screen)"
            if given[key] == picture,
                read(client, getter, space as NSString, screen, nil)?.path == picture.path
            {
                continue
            }
            if write(client, setter, picture as NSURL, space as NSString, screen, 0, nil).boolValue {
                given[key] = picture
                count += 1
            }
        }
        return count
    }
}
