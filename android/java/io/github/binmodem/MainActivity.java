package io.github.binmodem;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * The NativeActivity the Rust app runs in, plus the one thing native code
 * cannot do alone: open Android's own file picker (Google Photos, Drive,
 * Downloads and every other document provider) and get the answer back.
 *
 * The chosen document is a content URI, not a path, so it is copied into the
 * app's external files folder ("picked") and that path is what the Rust side
 * collects with takePicked().
 */
public class MainActivity extends NativeActivity {
    private static final int PICK = 0x4249; // "BI"

    /** The copied file's path, "" for cancelled, null while nothing is due. */
    private volatile String picked;

    /** The Google Photos app, which can hand over a picture of its own. */
    private static final String PHOTOS = "com.google.android.apps.photos";

    /**
     * Open a picker for these MIME types. With photos: Google Photos where it
     * is installed, else Android's photo picker (13 and later), else the
     * gallery. Without: the document picker -- Files, Drive, Downloads.
     */
    public void pickFile(final String[] mimeTypes, final boolean photos) {
        picked = null;
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                Intent intent;
                if (photos) {
                    intent = new Intent(Intent.ACTION_GET_CONTENT);
                    intent.setType("image/*");
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setPackage(PHOTOS);
                    if (intent.resolveActivity(getPackageManager()) == null) {
                        if (android.os.Build.VERSION.SDK_INT >= 33) {
                            intent = new Intent("android.provider.action.PICK_IMAGES");
                        } else {
                            intent = new Intent(Intent.ACTION_GET_CONTENT);
                            intent.setType("image/*");
                            intent.addCategory(Intent.CATEGORY_OPENABLE);
                            intent = Intent.createChooser(intent, null);
                        }
                    }
                } else {
                    intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setType("*/*");
                    if (mimeTypes != null && mimeTypes.length > 0) {
                        intent.putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes);
                    }
                }
                try {
                    startActivityForResult(intent, PICK);
                } catch (Exception e) {
                    picked = "";
                }
            }
        });
    }

    /** The answer once, then null again. */
    public String takePicked() {
        String p = picked;
        if (p != null) {
            picked = null;
        }
        return p;
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != PICK) {
            return;
        }
        final Uri uri = (resultCode == RESULT_OK && data != null) ? data.getData() : null;
        Log.i("BinModem", "picker: result " + resultCode + ", " + uri);
        if (uri == null) {
            picked = "";
            return;
        }
        // A Drive file may have to be downloaded first: off the UI thread.
        new Thread(new Runnable() {
            @Override
            public void run() {
                String path = copy(uri);
                Log.i("BinModem", "picker: copied to " + path);
                picked = path;
            }
        }).start();
    }

    private String copy(Uri uri) {
        String name = "picked";
        try (Cursor c = getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && !c.isNull(0)) {
                name = c.getString(0);
            }
        } catch (Exception e) {
            // Keep the plain name.
        }
        name = name.replaceAll("[/\\\\]", "_");
        // The app's own private storage, always writable: the shared
        // external folder refused a write on one Android 11.
        File dir = new File(getFilesDir(), "picked");
        dir.mkdirs();
        File out = new File(dir, name);
        try (InputStream in = getContentResolver().openInputStream(uri);
             OutputStream os = new FileOutputStream(out)) {
            if (in == null) {
                return "";
            }
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                os.write(buf, 0, n);
            }
            return out.getAbsolutePath();
        } catch (Exception e) {
            Log.w("BinModem", "picker: could not copy " + uri, e);
            return "";
        }
    }
}
