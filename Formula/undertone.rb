class Undertone < Formula
  desc "Lower your music while Claude speaks, and while you talk back"
  homepage "https://github.com/ChefControl/undertone"
  url "https://github.com/ChefControl/undertone/releases/download/v0.2.0/Undertone.zip"
  sha256 "4cfa679a9dedba79e26413f91d8c8b891e3edce19e2674af72d71d85c5c019cd"
  license any_of: ["MIT", "Apache-2.0"]

  bottle do
    root_url "https://github.com/ChefControl/undertone/releases/download/v0.2.0"
    sha256 cellar: :any_skip_relocation, all: "1cb7a31526371dfef1ff6da6121036e3fb498b1667f2f07da87e2e90dae583e6"
  end

  depends_on macos: :sonoma

  def install
    # Homebrew has already stepped into Undertone.app. `undertone install` puts
    # the app together again from this one file.
    bin.install "Contents/MacOS/undertone"
  end

  def caveats
    <<~EOS
      To put Undertone.app in ~/Applications, now and after each upgrade, run:
        undertone install
    EOS
  end

  test do
    assert_match "undertone #{version}", shell_output("#{bin}/undertone --version")
    system bin/"undertone", "install", "--dir", testpath
    assert_path_exists testpath/"Undertone.app/Contents/MacOS/undertone"
    system "/usr/bin/codesign", "--verify", "--strict", testpath/"Undertone.app"
  end
end
