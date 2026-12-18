import com.eteks.sweethome3d.io.HomeFileRecorder;
import com.eteks.sweethome3d.model.Home;

/**
 * Compatibility test: reads a .sh3d file with the original Sweet Home 3D reader and saves it
 * again with Sweet Home 3D's own writer, as if a user opened and saved it there.
 *
 * Usage: java -cp "SweetHome3D.jar;." ResaveHome in.sh3d out.sh3d
 * Exit code 0 = saved, 1 = error.
 */
public class ResaveHome {
  public static void main(String[] args) {
    try {
      // Same configuration as the application itself (see ReadHome)
      HomeFileRecorder recorder = new HomeFileRecorder(0, false, null, false, true, true);
      Home home = recorder.readHome(args[0]);
      recorder.writeHome(home, args[1]);
      System.out.println("SAVED " + args[1]);
    } catch (Throwable t) {
      System.out.println("FAIL " + args[0] + ": " + t);
      t.printStackTrace(System.out);
      System.exit(1);
    }
  }
}
