# Android dialog QA (opt-in)

The fixture renders the production Compose playlist dialogs using Robolectric native graphics
and an Android API 35 framework. It does not initialize Lunavo's Application, sign in,
contact the music service, or use media. The extra dependencies are test-only and are
enabled only with this Gradle init script. Use JDK 21 and the normal project Android SDK.

From the android directory:
```sh
./gradlew --no-configuration-cache -PlunavoHistoryPreview=true -I qa/dialogs/visual.gradle :app:testDebugUnitTest --tests '*DialogRenderTest'
```

The PNGs are written to app/build/qa-dialogs. Cases: create (light/dark), create
in a 627×296 landscape viewport, and delete with large type. The tests enter text,
activate the actual footer, and use in-memory callbacks. This is a host
renderer; it does not substitute for OEM keyboard or accessibility testing on a phone.
