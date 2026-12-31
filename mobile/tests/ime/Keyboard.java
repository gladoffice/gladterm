package dev.gladterm.ime;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Color;
import android.inputmethodservice.InputMethodService;
import android.os.Build;
import android.util.DisplayMetrics;
import android.view.View;
import android.view.inputmethod.InputConnection;

/**
 * A keyboard that a test controls with broadcasts. It marks text while composing
 * and commits it as a Chinese keyboard does, and it reports how often it was hidden.
 */
public class Keyboard extends InputMethodService {
    private int height = 260;
    private int hidden;
    private View view;

    private final BroadcastReceiver commands = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            boolean done = true;
            InputConnection field = getCurrentInputConnection();
            String compose = intent.getStringExtra("compose");
            String commit = intent.getStringExtra("commit");
            if (compose != null) done = field != null && field.setComposingText(compose, 1);
            if (commit != null) done = field != null && field.commitText(commit, 1);
            if (intent.hasExtra("height")) {
                height = intent.getIntExtra("height", height);
                if (view != null) view.requestLayout();
            }
            setResultCode(done ? 1 : 0);
            setResultData(String.valueOf(hidden));
        }
    };

    @Override
    public void onCreate() {
        super.onCreate();
        IntentFilter filter = new IntentFilter("dev.gladterm.ime.TYPE");
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(commands, filter, Context.RECEIVER_EXPORTED);
        } else {
            registerReceiver(commands, filter);
        }
    }

    @Override
    public void onDestroy() {
        unregisterReceiver(commands);
        super.onDestroy();
    }

    @Override
    public View onCreateInputView() {
        view = new View(this) {
            @Override
            protected void onMeasure(int width, int unused) {
                // Leave more than half of the screen to the app, also in landscape.
                DisplayMetrics screen = getResources().getDisplayMetrics();
                int size = Math.min((int) (height * screen.density), screen.heightPixels * 45 / 100);
                setMeasuredDimension(MeasureSpec.getSize(width), size);
            }
        };
        view.setBackgroundColor(Color.DKGRAY);
        return view;
    }

    @Override
    public void onWindowHidden() {
        super.onWindowHidden();
        hidden++;
    }

    @Override
    public boolean onEvaluateFullscreenMode() {
        return false;
    }

    // An emulator has a hardware keyboard, which would hide this one.
    @Override
    public boolean onEvaluateInputViewShown() {
        super.onEvaluateInputViewShown();
        return true;
    }
}
