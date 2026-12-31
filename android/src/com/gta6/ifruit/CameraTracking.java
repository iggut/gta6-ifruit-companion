package com.gta6.ifruit;

import android.app.Activity;
import android.widget.CheckBox;
import android.widget.LinearLayout;

/** Optional AR build extension. The normal application never supplies a Factory. */
interface CameraTracking {
    interface Pan {
        void move(float rightMetres, float upMetres);
    }

    interface Factory {
        CameraTracking create(Activity host, LinearLayout bar, Pan pan);
    }

    CheckBox addOption(LinearLayout settings);
    void request();
    void focus(boolean focused);
    void stop();
}
