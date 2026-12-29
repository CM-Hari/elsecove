# Where the device numbers come from

This belongs to `list.rs`, the rows, and `layout.rs`, the bars. It says which numbers to trust.

| Mark | Meaning |
|---|---|
| **Measured** | Read from Safari in the iOS 26.5 simulator, or from the original app itself, on 25 December 2026 |
| **Published** | From the maker, from source code, or measured and published by someone else |
| **Estimate** | Worked out from similar devices. Check on a real one before you rely on it. In the list, a device whose page width is an estimate has `est: true` |

## Screens and bodies

| Devices | Screen size and pixel ratio | Body in mm | Corners and camera |
|---|---|---|---|
| iPhone, iPad | Published. iPhone 17 and iPad Air 11 also measured | Published | Published; the camera area of the 18 Pro and 17e is an estimate |
| Pixel 10a, Pixel Tablet | Published | Published; the tablet's is worked out from Android Studio's frame | Published |
| Pixel 11, 11 Pro, 11 Pro XL | Panel published, ratio carried over from the matching Pixel 10 | Published | Carried over from the Pixel 10 |
| iPhone Duo, closed and open | Published by Apple and measured by others; marked `est` because nothing was checked on a real one | Published | Corners and camera published by others; the areas a page keeps clear on the open screen are an estimate |
| Pixel 11 Pro Fold | Estimate | Published | Estimate |
| Galaxy Z Flip8, closed | 948 x 1048 pixels, published by a phone network. 474 x 524 at a ratio of 2 is what [Playwright](https://github.com/microsoft/playwright/blob/main/packages/isomorphic/deviceDescriptorsSource.json) uses for the Flip7, whose cover screen has as many pixels. **Estimate** | [Published](https://deviceguides.vodafone.co.uk/samsung/galaxy-z-flip8-android-17/specifications) | The two cameras and the light measured from [Samsung's own picture](https://www.samsung.com/au/mobile/buying-guide/galaxy-z-flip8-features-specs/). Corners and buttons are estimates |
| Samsung, Xiaomi | **Estimate.** No source gives the default ratio, and it decides the page width | Published | Estimate |

Body colours are sampled by eye, so they are close and not exact. Where the buttons of Android phones sit is judged from photos.

## Room each browser leaves for the page

Heights in portrait, with the bars open and after scrolling.

| Browser | Example | Source |
|---|---|---|
| Safari on iPhone | 714, then 754 on an iPhone 17 | Measured on the 17. Other models use the same sum: screen, minus status bar, minus 98 or 58 |
| Safari on iPhone Duo | 382 x 580, then 618, closed. 669 x 867, then 902, open. On its side 594 x 368 closed and 951 x 585 open | Published in [WebKit's Safari 27.1 notes](https://webkit.org/blog/18486/webkit-features-for-safari-27-1/) |
| Chrome and Brave on iPhone Duo | 382 x 556 and 382 x 546, closed | **Estimate** |
| Safari on iPad | 1094, then 1123 on an iPad Air 11 | Measured on the Air 11, the same bars assumed on the others |
| Chrome on Android phones | 778, then 858 on a Pixel 11 | Worked out from Chrome's source: a 56 pixel toolbar and a 24 pixel gesture strip |
| Brave on Android phones | Same as Chrome | Read in Brave's source |
| Chrome and Brave on the closed Galaxy Z Flip8 | 474 x 416, then 496 | **Estimate.** The same bars as on other Android phones. The page runs under the two cameras, as with the phone's full screen choice; Samsung also has one that stops above them, which is not drawn |
| Chrome and Brave on iPhone | 690 on a 402 x 874 screen | **Estimate** from sizes in their source code |
| Chrome and Brave on tablets | | **Estimate** |

Drawn layouts: Safari's default Compact layout, and Chrome's classic one. Safari's Bottom and Top layouts, and the bottom bar Chrome started to roll out in 2026, are not drawn.

The sources for the iPhone Duo: [WebKit](https://webkit.org/blog/18486/webkit-features-for-safari-27-1/), [safearea.info](https://safearea.info/iphone-duo), [Apple's design guidance](https://developer.apple.com/design/human-interface-guidelines/designing-for-iphone-duo.md), [Mike Piontek](https://mikepiontek.com/journal/iphone-duo-safari.html) and [iphoneduosupport.com](https://iphoneduosupport.com/blog/websites-on-iphone-duo/).

If you own one of the devices marked as an estimate, open a page on it that shows `innerWidth`, `innerHeight` and `devicePixelRatio`, and correct the row.

## Drawings and names

Every body, bar and icon is drawn by our own code from these numbers. No artwork, frame, font or logo from Apple, Google, Samsung, Xiaomi or Brave is included. The wallpaper of the lock and home screen (`screens/device/glass.webp`) is ours too: a program that belongs to the original app drew it. Please keep it that way: Apple's and Samsung's terms forbid shipping theirs. In a README or on a website, show a phone without a model name.

iPhone, iPad and Safari are trademarks of Apple Inc. Pixel, Android and Chrome are trademarks of Google LLC. Galaxy is a trademark of Samsung Electronics. Redmi is a trademark of Xiaomi. Brave is a trademark of Brave Software. They are used only to say what is being shown.
