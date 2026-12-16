Pod::Spec.new do |s|
  s.name           = 'XrayVpn'
  s.version        = '1.0.0'
  s.summary        = 'The VPN and the logic of We1ssConnect'
  s.license        = 'MIT'
  s.author         = 'WeIbSchatten'
  s.homepage       = 'https://github.com/WeIbSchatten/We1ssConnect'
  s.platforms      = { :ios => '16.4' }
  s.swift_version  = '5.9'
  s.source         = { git: 'https://github.com/WeIbSchatten/We1ssConnect.git' }
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  # Tunnel/ belongs to the VPN extension, see scripts/ios-add-tunnel.rb.
  s.source_files = '*.swift', 'Shared/*.swift'
  # Built by scripts/build-ios-libs.sh.
  s.vendored_frameworks = 'Frameworks/We1ssCore.xcframework', 'Frameworks/We1ssRust.xcframework'
  s.frameworks = 'NetworkExtension', 'Network', 'Security', 'SystemConfiguration'
  s.libraries = 'resolv'
  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES' }
end
