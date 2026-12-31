import UniformTypeIdentifiers
import SwiftUI
import AppKit

enum Step: Int {
    case connect, review, installed, started

    var title: String {
        ["Connect your tablet", "Ready to install", "ZMarkable is installed", "Starting ZMarkable"][rawValue]
    }
}

final class Model: ObservableObject {
    @Published var step = Step.connect
    @Published var busy = false
    @Published var error = ""
    @Published var status = ""
    @Published var update = false
    @Published var rollbackAvailable = false
    @Published var restored = false
    @Published var repair = false
    @Published var style = ""
    @Published var boot = "A"
    @Published var removed = false
    var xovi: Bool { style == "xovi" }
    var warning: String {
        xovi ? "Three presses will switch systems instead of running XOVI. The original handler is backed up on the tablet." :
        "Adds a power button service to stock A. The installer briefly mounts the system partition writable. The stock app stays unchanged."
    }
    @Published var keyPath = ""
    @Published var cloudHost = ""
    @Published var caPath = ""
    var setup: Bool { step == .review && !update }
    var incomplete: Bool { setup && (cloudHost.isEmpty != caPath.isEmpty) }
    private var ticket = ""
    var action: String {
        switch step {
        case .connect: return "Check tablet"
        case .review: return repair ? "Repair switching" : update ? "Update ZMarkable" : "Install ZMarkable"
        case .installed: return "Start ZMarkable"
        case .started: return "Done"
        }
    }

    static func run(_ args: [String], progress: @escaping (String) -> Void) throws -> String {
        let process = Process()
        let pipe = Pipe()
        let resources = Bundle.main.resourceURL!
        let folder = resources.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("ZMarkable Data")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                              attributes: [.posixPermissions: 0o700])
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-I","-B", resources.appendingPathComponent("engine.py").path, folder.path] + args
        process.standardOutput = pipe
        process.standardError = pipe
        try process.run()
        var data = Data()
        while true {
            let part = pipe.fileHandleForReading.availableData
            if part.isEmpty { break }
            data.append(part)
            if let line = String(decoding: data, as: UTF8.self).split(separator: "\n").last,
               !line.contains(" ") || line.count < 64 { progress(String(line)) }
        }
        process.waitUntilExit()
        let result = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        guard process.terminationStatus == 0 else {
            throw NSError(domain: "Installer", code: 1, userInfo: [NSLocalizedDescriptionKey: String(result.suffix(300))])
        }
        return result.components(separatedBy: "\n").last ?? ""
    }

    func advance(rollback: Bool = false, remove: Bool = false) {
        guard !busy else { return }
        if step == .started { NSApp.terminate(nil); return }
        var request = step == .connect ? ["check"] : [step == .review ? "install" : "start", ticket]
        if step == .review { request.append(style) }
        if setup { request += [keyPath, cloudHost, caPath, boot] }
        let args = remove ? ["remove",ticket,style] : rollback ? ["rollback", ticket,style] : request
        busy = true
        error = ""
        status = step == .connect ? "Checking USB, stock OS and storage" : "Verifying tablet"
        let hold = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled],
                                                        reason: "ZMarkable installation")
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try Self.run(args) { line in
                DispatchQueue.main.async { self.status = line }
            }}
            DispatchQueue.main.async {
                ProcessInfo.processInfo.endActivity(hold)
                self.busy = false
                do {
                    let response = try result.get()
                    self.removed = response == "removed"
                    if self.removed { self.step = .connect; return }
                    if response == "started" { self.step = .started; return }
                    let fields = response.split(separator: " ")
                    guard fields.count == 3, fields[1].count == 64, ["clean","xovi","legacy"].contains(String(fields[2])),
                          ["ready", "repair", "update", "install", "recoverable", "restored"].contains(String(fields[0])) else {
                        throw CocoaError(.fileReadCorruptFile)
                    }
                    self.ticket = String(fields[1])
                    self.style = String(fields[2])
                    self.repair = fields[0] == "repair"
                    self.update = fields[0] == "update" || self.repair
                    self.rollbackAvailable = fields[0] == "recoverable"
                    self.restored = fields[0] == "restored"
                    self.step = self.rollbackAvailable || self.restored || fields[0] == "ready" ? .installed : .review
                } catch {
                    self.step = .connect
                    self.error = error.localizedDescription
                }
            }
        }
    }
}

struct Brand: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: 2, y: 9))
        p.addQuadCurve(to: CGPoint(x: 39, y: 5), control: CGPoint(x: 16, y: -3))
        p.addQuadCurve(to: CGPoint(x: 13, y: 30), control: CGPoint(x: 45, y: 9))
        p.addQuadCurve(to: CGPoint(x: 43, y: 33), control: CGPoint(x: 36, y: 24))
        p.addQuadCurve(to: CGPoint(x: 3, y: 40), control: CGPoint(x: 23, y: 31))
        p.addQuadCurve(to: CGPoint(x: 29, y: 9), control: CGPoint(x: -7, y: 36))
        p.closeSubpath()
        return p
    }
}

struct PublicIdentity: Decodable, Identifiable {
    let path: String
    let fingerprint: String
    var id: String { path }
    var title: String { URL(fileURLWithPath:path).lastPathComponent + "  ·  " + String(fingerprint.prefix(10)) }
    static func scan() -> [PublicIdentity] {
        let p=Process(), out=Pipe()
        p.executableURL=URL(fileURLWithPath:"/usr/bin/python3")
        p.arguments=["-I","-B",Bundle.main.resourceURL!.appendingPathComponent("send_key.py").path,"list"]
        p.standardOutput=out
        p.standardError=FileHandle.nullDevice
        do {
            try p.run()
            let data=out.fileHandleForReading.readDataToEndOfFile()
            p.waitUntilExit()
            return try JSONDecoder().decode([PublicIdentity].self,from:data)
        }catch{return []}
    }
}
struct Wizard: View {
    @ObservedObject var model: Model
    @State private var confirm = false
    @State private var rollback = false
    @State private var remove = false
    @State private var first = false
    @State private var wantSSH = false
    @State private var wantCloud = false
    func stockLogin(){
        let url=Bundle.main.resourceURL!.appendingPathComponent("Connect.command")
        if !NSWorkspace.shared.open(url){model.error="Cannot open Terminal. See First connection."}
    }
    @State private var offer = false
    @State private var pub = ""
    @State private var choices: [PublicIdentity] = []
    @State private var sent = false
    func publicPicker(_ path: Binding<String>) -> some View {
        VStack(alignment:.leading,spacing:8) {
            if !choices.isEmpty {
                Picker("Public key",selection:path){
                    Text(choices.count>1 ? "Choose a public key" : "No key").tag("")
                    ForEach(choices){item in Text(item.title).tag(item.path)}
                    if !path.wrappedValue.isEmpty && !choices.contains(where:{$0.path==path.wrappedValue}) {
                        Text(URL(fileURLWithPath:path.wrappedValue).lastPathComponent).tag(path.wrappedValue)
                    }
                }
            }
            selectFile("Browse…",path:path,extensions:["pub"])
        }.onAppear{
            let found=PublicIdentity.scan()
            choices=found
            if found.count==1 && path.wrappedValue.isEmpty {path.wrappedValue=found[0].path}
        }
    }
    @State private var response = ""
    @State private var sending = false
    var firstConnection: some View {
        VStack(alignment: .leading, spacing: 15) {
            Text("First connection").font(.title.bold())
            Text("Developer mode erases all local files and disables software verification. Confirm backups before you proceed. The installer never enables this mode.").foregroundStyle(.red)
            Text("1   Finish stock setup. In Settings → General → Software, tap the version → Advanced → Developer mode. Follow the reset prompts only if you accept data loss. Skip this step if already enabled.")
            Link("Read reMarkable’s developer mode instructions", destination: URL(string:"https://support.remarkable.com/articles/Knowledge/Developer-mode")!)
            Text("2   Connect USB. Find the stock login under Settings → General → Help → About → Copyrights and licenses → GPLv3 Compliance.")
            Text("3   If stock key login already works, close this guide. Otherwise use the button below, verify the host and enter the stock password in Terminal. Keep Terminal open until installation ends. Stop it with Control-C.")
            Button("Open stock sign-in in Terminal"){first=false;stockLogin()}
            Text("4   Choose Check tablet. A different stock build, slot or storage layout can prevent installation. Do not change partitions to bypass a failed check.")
            Button("Close"){ first = false }
        }.padding(28).frame(width:540)
    }
    func sendOffer(){
        sending=true
        let key=pub
        response="Sending public key over USB…"
        DispatchQueue.global(qos:.userInitiated).async{
            let process=Process(), output=Pipe()
            process.executableURL=URL(fileURLWithPath:"/usr/bin/python3")
            process.arguments=["-I","-B",Bundle.main.resourceURL!.appendingPathComponent("send_key.py").path,key]
            process.standardInput=FileHandle.nullDevice;process.standardOutput=output;process.standardError=FileHandle.nullDevice
            var msg="Check the tablet before retrying."
            var ok=false
            do{
                try process.run()
                let result=String(decoding:output.fileHandleForReading.readDataToEndOfFile(),as:UTF8.self)
                process.waitUntilExit()
                ok=process.terminationStatus==0
                if !result.isEmpty {msg=result}
            }catch{}
            let result=msg.trimmingCharacters(in:.whitespacesAndNewlines)
            let success=ok && result.count==43
            DispatchQueue.main.async{sent=success;response=result;sending=false}
        }
    }
    var keyOffer: some View{
        VStack(alignment:.leading,spacing:15){
            Text("Allow SSH access").font(.title2.bold())
            if sent {
                Text("Check the tablet").font(.headline)
                Text(String(response.prefix(10))).font(.system(size:36,weight:.bold,design:.monospaced))
                Text("Tap Trust key on the tablet only if the ID matches. If the prompt is hidden, open Settings → Remote access → Review incoming key within 3 minutes.")
                Text("SHA256:"+response).font(.caption.monospaced()).textSelection(.enabled)
            } else {
                Text("Connect your tablet by USB and leave ZMarkable on Home.")
                publicPicker($pub)
                Text("Send only a public key. Approve on the tablet to grant shell access. Check which computer will have access before confirming.").foregroundStyle(.secondary)
                Text(response).fixedSize(horizontal:false, vertical:true)
            }
            HStack{
                Button("Close"){offer=false;sent=false;pub="";response=""}
                Spacer()
                if !sent {Button("Send to tablet"){sendOffer()}.disabled(pub.isEmpty)}
            }
        }.disabled(sending).padding(28).frame(width:520).interactiveDismissDisabled()
    }

    func selectFile(_ title: String, path: Binding<String>, extensions: [String]) -> some View {
        HStack {
            Button(title) {
                let panel = NSOpenPanel()
                panel.allowsMultipleSelection = false
                panel.canChooseDirectories = false
                panel.allowedContentTypes = extensions.compactMap { UTType(filenameExtension: $0) }
                if panel.runModal() == .OK, let url = panel.url { path.wrappedValue = url.path }
            }
            Text(path.wrappedValue.isEmpty ? "None" : URL(fileURLWithPath: path.wrappedValue).lastPathComponent)
                .foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            if !path.wrappedValue.isEmpty { Button("Clear") { path.wrappedValue = "" } }
        }
    }

    var firstSetup: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Start offline or add services").font(.headline)
            Text("Notes, reading and USB file transfer work without an account.").foregroundStyle(.secondary)
            Toggle("Allow SSH connections to ZMarkable",isOn:$wantSSH)
                .onChange(of:wantSSH){enabled in if !enabled {model.keyPath=""}}
            if wantSSH {
                publicPicker($model.keyPath)
                Text(model.keyPath.isEmpty ? "Select an RSA .pub or turn off SSH to continue." : "This public key grants shell access. Your private key stays on the Mac.").font(.callout).foregroundStyle(.secondary)
            }
            Divider()
            Toggle("Use my rmfakecloud server",isOn:$wantCloud)
                .onChange(of:wantCloud){enabled in if !enabled {model.cloudHost="";model.caPath=""}}
            if wantCloud {
                TextField("Server name, for example books.example.org",text:$model.cloudHost)
                selectFile("Choose trusted root certificate",path:$model.caPath,extensions:["der","cer"])
                Text("Choose a DER root from your server administrator. Link on the tablet after installation. Downloads only.").font(.callout).foregroundStyle(.secondary)
            }else{
                Text("Choose a cloud server now if needed. A local library cannot switch to a new primary server later.").foregroundStyle(.secondary).font(.callout)
            }
        }.disabled(model.busy)
    }
    var description: String {
        switch model.step {
        case .connect: return "Connect one Paper Pro with a USB data cable. Charge to at least 30%. Leave the original reMarkable software running."
        case .review: return model.repair ? "The firmware is already installed. Restore the button shortcut for this version." : model.update ?
            "Your default OS, SSH and cloud settings carry over from B. The previous firmware will be saved on this Mac for rollback." :
            "Your tablet passed the initial checks. The installer will check free space and put ZMarkable in slot B. The original system stays in A."
        case .installed: return model.style == "legacy" ? "Previous firmware restored. Its original button behaviour is back. Use USB to start B." : "Press power three times to switch systems. The default takes effect after the first ZMarkable start. Change it in Settings → Power & sleep → Launcher."
        case .started: return "Wait for Setup Assistant or Home. Reopen the guide in Settings. Press power three times to return to stock on supported versions."
        }
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack {
                Brand().frame(width: 46, height: 44)
                Text("ZMarkable").font(.title2.bold()) + Text("  Installer").font(.title2).foregroundColor(.secondary)
                Spacer()
                Text("PAPER PRO   /   USB").font(.caption.monospaced().bold()).foregroundStyle(.secondary)
                Menu {
                    if model.step == .installed && model.style != "legacy" {
                        Button(model.xovi ? "Restore XOVI gesture…" : "Remove power shortcut…"){remove=true}
                    }
                    Button("Manage access on a tablet running ZMarkable…"){offer=true} }
                label: { Image(systemName:"ellipsis.circle") }.menuStyle(.borderlessButton).fixedSize().disabled(model.busy)
            }
            HStack(spacing: 5) {
                ForEach(0..<3) { i in Rectangle().fill(i <= model.step.rawValue ? Color.primary : Color.secondary.opacity(0.2)).frame(height: 3) }
            }
            Text(model.repair && model.step == .review ? "Repair switching" : model.step == .installed && model.restored ? "Previous firmware restored" : model.step == .review && model.update ? "Ready to update" : model.step.title).font(.system(size: 30, weight: .bold))
            Text(description).font(.body).lineSpacing(4).fixedSize(horizontal: false, vertical: true)
            ScrollView {
            VStack(alignment:.leading,spacing:15) {
            if model.removed { Label("Original button behaviour restored. ZMarkable remains in B.", systemImage:"checkmark.circle.fill") }
            if model.step == .review {
                VStack(alignment:.leading,spacing:8) {
                    Label("Three presses to switch systems",systemImage:"power").font(.headline)
                    Text(model.warning).foregroundStyle(model.xovi ? Color.orange : Color.secondary)
                    if model.setup {
                        Picker("Default after first launch",selection:$model.boot) {
                            Text("reMarkable OS").tag("A")
                            Text("ZMarkable").tag("B")
                        }.pickerStyle(.segmented)
                        Text("The default applies after starting ZMarkable. Three short presses switch for one session.").font(.callout)
                    }
                }.padding(16).background(Color.primary.opacity(0.045),in: RoundedRectangle(cornerRadius:12)).disabled(model.busy)
            }
            if model.step == .connect {
                VStack(alignment:.leading,spacing:12){
                    Text("1   Prepare your tablet").font(.headline)
                    Text("A new tablet needs Developer mode. Enabling it erases local files. Back up your work before you continue.").foregroundStyle(.red)
                    Button("First connection • Instructions"){first=true}
                    Divider()
                    Text("2   Sign in to the original system").font(.headline)
                    Text("Find the password under Settings → General → Help → About → Copyrights and licenses → GPLv3 Compliance. Enter it in Terminal. If you already have SSH access, go straight to Check tablet.")
                    Button("Sign in via USB…"){stockLogin()}
                }.fixedSize(horizontal:false, vertical:true).disabled(model.busy)
            }
            if model.step == .started { Button("Manage SSH access via USB…"){offer=true} }
            
            if model.setup { firstSetup } else if model.step != .connect {

            VStack(spacing: 14) {
                Label("A     Stock OS", systemImage: "lock.fill").frame(maxWidth: .infinity, alignment: .leading)
                    .overlay(Text(model.style == "legacy" ? "Restored gesture" : model.step == .review ? "Button service" : "Switch enabled").foregroundStyle(.secondary), alignment: .trailing)
                Divider()
                Label("B     ZMarkable", systemImage: "square.stack.3d.up.fill").frame(maxWidth: .infinity, alignment: .leading)
                    .overlay(Text(model.step == .connect ? "Not checked" : model.step == .review ? (model.update ? "Update" : "New install") : "Verified").foregroundStyle(.secondary), alignment: .trailing)
            }.font(.body.bold()).padding(18).background(Color.primary.opacity(0.045), in: RoundedRectangle(cornerRadius: 12))
            }
            }.frame(maxWidth:.infinity,alignment:.leading).padding(.trailing,6)
            }
            if model.busy {
                HStack { ProgressView().controlSize(.small); Text(model.status) }
                Text("Keep the USB cable connected.").foregroundStyle(.secondary)
            } else if !model.error.isEmpty {
                ScrollView { Text(model.error).foregroundStyle(.red).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }
            } else {
                Text(model.step == .connect ? "3   Check tablet verifies compatibility. It does not install anything." : "Back up documents separately. A stock update may overwrite B.")
                    .foregroundStyle(.secondary).font(.callout).lineSpacing(3)
            }
            Spacer(minLength: 0)
            HStack {
                if model.step == .review { Button("Back") { model.step = .connect } }
                if model.step == .installed { Button("Stay in stock OS") { NSApp.terminate(nil) } }
                if model.step == .installed && model.rollbackAvailable {
                    Button("Roll back…") { rollback = true; confirm = true }
                }
                Spacer()
                Button(model.action) {
                    if model.step == .review { rollback = false; confirm = true } else { model.advance() }
                }.disabled(model.incomplete || (model.setup && ((wantSSH && model.keyPath.isEmpty) || (wantCloud && (model.cloudHost.isEmpty || model.caPath.isEmpty))))).buttonStyle(.borderedProminent).tint(.primary).controlSize(.large)
            }.disabled(model.busy)
        }.padding(34).frame(width: 600, height: 710)
        .sheet(isPresented:$first){firstConnection}
        .sheet(isPresented:$offer){keyOffer}
        .alert("Restore original power button behaviour?",isPresented:$remove){
            Button("Cancel",role:.cancel){}
            Button("Restore",role:.destructive){model.advance(remove:true)}
        } message: {Text("Set reMarkable OS as default in Launcher first. This removes switching in A. Your documents and firmware stay in B. Use this Mac to restore switching.")}
        .alert(rollback ? "Restore previous firmware?" : model.action + "?", isPresented: $confirm) {
            Button("Cancel", role: .cancel) {}
            Button(rollback ? "Restore slot B" : model.action) { model.advance(rollback: rollback) }
        } message: { Text(rollback ? "Older releases may restore previous computer access and remove switching. Your library and settings stay in place." : model.warning + (model.setup ? " Default after first launch: " + (model.boot == "A" ? "reMarkable OS." : "ZMarkable.") : "") + " Back up your documents separately.") }
    }
}

class Delegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    let model = Model()
    var window: NSWindow!
    func applicationDidFinishLaunching(_ notification: Notification) {
        window = NSWindow(contentViewController: NSHostingController(rootView: Wizard(model: model)))
        window.styleMask = [.titled, .closable, .miniaturizable]
        window.setContentSize(NSSize(width: 600, height: 710))
        window.title = "ZMarkable Installer"
        window.delegate = self
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }
    func windowShouldClose(_ sender: NSWindow) -> Bool { !model.busy }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply { model.busy ? .terminateCancel : .terminateNow }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

let application = NSApplication.shared
let delegate = Delegate()
application.delegate = delegate
application.setActivationPolicy(.regular)
application.run()
