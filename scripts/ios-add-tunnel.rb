# Adds the VPN extension to the Xcode project that `expo prebuild` generates. Run before
# `pod install`: ruby scripts/ios-add-tunnel.rb
require 'json'
require 'xcodeproj'

ROOT = File.expand_path('..', __dir__)
MODULE = File.join(ROOT, 'modules/xray-vpn/ios')
expo = JSON.parse(File.read(File.join(ROOT, 'app.json')))['expo']
bundle = expo['ios']['bundleIdentifier']
group = expo['ios']['infoPlist']['We1ssAppGroup']

project = Xcodeproj::Project.open(Dir[File.join(ROOT, 'ios/*.xcodeproj')].first)
abort 'the project already has the extension' if project.targets.any? { |t| t.name == 'Tunnel' }
app = project.targets.find { |t| t.product_type == 'com.apple.product-type.application' }

tunnel = project.new_target(:app_extension, 'Tunnel', :ios, '16.4', nil, :swift)
files = project.main_group.new_group('Tunnel', MODULE)
sources = Dir[File.join(MODULE, '{Tunnel,Shared}/*.swift')].sort
tunnel.add_file_references(sources.map { |path| files.new_file(path) })
tunnel.frameworks_build_phase.add_file_reference(files.new_file(File.join(MODULE, 'Frameworks/We1ssCore.xcframework')))
%w[NetworkExtension Network Security SystemConfiguration].each { |name| tunnel.add_system_framework(name) }
tunnel.add_system_library_tbd('resolv')

version = expo['version']
# The extension must carry the app's own build number.
build = expo['ios']['buildNumber'] || version
tunnel.build_configurations.each do |config|
  config.build_settings.merge!(
    'PRODUCT_NAME' => 'Tunnel',
    'PRODUCT_BUNDLE_IDENTIFIER' => "#{bundle}.tunnel",
    'INFOPLIST_FILE' => File.join(MODULE, 'Tunnel/Info.plist'),
    'CODE_SIGN_ENTITLEMENTS' => File.join(MODULE, 'Tunnel/Tunnel.entitlements'),
    'WE1SS_APP_GROUP' => group,
    'MARKETING_VERSION' => version,
    'CURRENT_PROJECT_VERSION' => build,
    'SWIFT_VERSION' => '5.0',
    'IPHONEOS_DEPLOYMENT_TARGET' => '16.4',
    'TARGETED_DEVICE_FAMILY' => '1,2',
    'GENERATE_INFOPLIST_FILE' => 'NO',
    'APPLICATION_EXTENSION_API_ONLY' => 'YES',
    'SKIP_INSTALL' => 'YES',
    'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'x86_64',
    'LD_RUNPATH_SEARCH_PATHS' => ['$(inherited)', '@executable_path/Frameworks', '@executable_path/../../Frameworks']
  )
end

app.add_dependency(tunnel)
embed = app.new_copy_files_build_phase('Embed the VPN extension')
embed.symbol_dst_subfolder_spec = :plug_ins
embed.add_file_reference(tunnel.product_reference).settings = { 'ATTRIBUTES' => ['RemoveHeadersOnCopy'] }
app.build_configurations.each { |c| c.build_settings['EXCLUDED_ARCHS[sdk=iphonesimulator*]'] = 'x86_64' }
project.save
puts "Tunnel #{version} is in #{project.path}"
