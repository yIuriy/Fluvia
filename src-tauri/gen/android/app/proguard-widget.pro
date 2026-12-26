# Regras do widget de tela inicial (lidas pelo build de release: build.gradle.kts inclui **/*.pro).
#
# O WorkManager cria o banco (Room) e os workers por reflexão. Sem estas regras o R8 remove
# os construtores e o app inteiro cai ao iniciar:
#   NoSuchMethodException: androidx.work.impl.WorkDatabase_Impl.<init> []

-keep class * extends androidx.room.RoomDatabase { <init>(); }
-keep class androidx.work.impl.WorkDatabase_Impl { *; }
-keep class * extends androidx.work.ListenableWorker {
    public <init>(android.content.Context, androidx.work.WorkerParameters);
}

# Widget e worker do Fluvia (referenciados pelo manifesto e pelo WorkManager).
-keep class com.appclima.desktop.FluviaWidget { *; }
-keep class com.appclima.desktop.WidgetWorker { *; }

# Funções em Rust chamadas por nome (AlertWork.kt).
-keep class com.appclima.desktop.Background { *; }
# Chamada pelo JavaScript do Painel (window.FluviaPower).
-keep class com.appclima.desktop.PowerBridge { *; }
