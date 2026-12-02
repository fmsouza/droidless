package io.github.fmsouza.droidless.sample;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

/** The sample's one screen: a line of text, with no library beyond the platform. */
public final class MainActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        TextView text = new TextView(this);
        text.setText("Built and signed by droidless.");
        setContentView(text);
    }
}
