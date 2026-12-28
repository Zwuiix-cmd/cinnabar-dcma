package app.cinnabar.probe;
import android.app.Activity; import android.os.Bundle; import android.util.Log;
public final class ProbeActivity extends Activity {
    static { System.loadLibrary("mini"); }
    @Override protected void onCreate(Bundle b) { super.onCreate(b); SignInWindow.attach(this);
        String[] steps = getIntent().getStringExtra("steps").split(" ");
        new Thread(() -> { for (int i = 0; i < steps.length; i += 2) Log.i("PROBE", drive(getApplicationContext(), steps[i], steps[i + 1])); Log.i("PROBE", "DONE"); }).start(); }
    static native String drive(android.content.Context app, String mode, String url);
}
