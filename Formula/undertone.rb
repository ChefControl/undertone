class Undertone < Formula
  desc "Lower your music while Claude speaks, and while you talk back"
  homepage "https://github.com/ChefControl/undertone"
  url "https://github.com/ChefControl/undertone.git", tag: "v0.2.0"
  license any_of: ["MIT", "Apache-2.0"]
  head "https://github.com/ChefControl/undertone.git", branch: "main"

  depends_on "rust" => :build
  depends_on macos: :sonoma

  def install
    system "cargo", "install", *std_cargo_args
  end

  def caveats
    <<~EOS
      To put Undertone.app in ~/Applications, now and after each upgrade, run:
        undertone install
    EOS
  end

  test do
    assert_match(/^undertone \d+\.\d+\.\d+$/, shell_output("#{bin}/undertone --version"))
    system bin/"undertone", "install", "--dir", testpath
    assert_path_exists testpath/"Undertone.app/Contents/MacOS/undertone"
  end
end
