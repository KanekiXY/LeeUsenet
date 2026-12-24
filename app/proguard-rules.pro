-keep class com.cinebridge.app.RustBridge { *; }
-keepclasseswithmembernames class * {
    native <methods>;
}
-keep class com.cinebridge.app.data.** { *; }
-keep class com.cinebridge.app.TransferRefreshWorker { *; }
-keepclassmembers class com.cinebridge.app.CineBridgeViewModel {
    public <init>(android.app.Application);
}
-keepattributes *Annotation*

# WorkManager/Room load WorkDatabase_Impl by name via reflection.
-keep class androidx.work.impl.WorkDatabase { *; }
-keep class androidx.work.impl.WorkDatabase_Impl { *; }
-keep class * extends androidx.room.RoomDatabase { <init>(); }
