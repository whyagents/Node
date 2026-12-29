// SPDX-License-Identifier: MIT
pragma solidity 0.8.34;

import {Base, Line} from "./Base.sol";
import {WhyPayouts} from "../src/WhyPayouts.sol";
import {WhyToken} from "../src/WhyToken.sol";

/// Random actions in random order by every key and by strangers. A second, very
/// plain set of books says before each action whether it must succeed; the
/// contract has to agree every time.
contract Everyone is Base {
    uint256 private constant WALLETS = 4;

    struct Posted {
        Line[] lines;
        bytes32 root;
        uint256 total;
        uint256 from;
        bool cancelled;
    }

    Posted[] private lists;
    address private poster = POSTER;
    bool private paused;
    uint256 private paid;
    mapping(address => uint256) private got;
    uint256 private recovered;
    uint256 private recoverFrom;
    uint256 private recoverAmount;
    uint256 public funded;
    /// How often each action succeeded, to see that the test really does things.
    mapping(string => uint256) public done;

    function setUp() public override {
        super.setUp();
        funded = token.balanceOf(address(pay));
    }

    function wallet(uint256 i) private pure returns (address) {
        // forge-lint: disable-next-line(unsafe-typecast)
        return address(uint160(0xAA00 + i % WALLETS));
    }

    function who(uint256 i) private view returns (address) {
        address[4] memory all = [OWNER, poster, GUARDIAN, STRANGER];
        return all[i % 4];
    }

    /// The list that must count now, by the plain books: the newest one that was
    /// not cancelled and has waited long enough.
    function counting() private view returns (bool found, uint256 at) {
        for (uint256 i = lists.length; i > 0; --i) {
            if (!lists[i - 1].cancelled && block.timestamp >= lists[i - 1].from) return (true, i - 1);
        }
    }

    /// The newest list that was accepted and not cancelled, if it still waits.
    function waiting() private view returns (bool, uint256) {
        for (uint256 i = lists.length; i > 0; --i) {
            if (!lists[i - 1].cancelled) return (block.timestamp < lists[i - 1].from, i - 1);
        }
        return (false, 0);
    }

    function act(address as_, bytes memory call, bool must, string memory name) private {
        vm.prank(as_);
        (bool ok,) = address(pay).call(call);
        require(ok == must, name);
        if (ok) ++done[name];
    }

    // ------------------------------------------------------------- the actions

    function letTimePass(uint256 seconds_) external {
        vm.warp(block.timestamp + seconds_ % 5 days);
    }

    /// Honest lists, greedy lists and lists that take something back.
    function post(uint256 seed, uint256 by) public {
        (bool found, uint256 at) = counting();
        (bool earlier,) = waiting();
        Posted storage list = lists.push();
        for (uint256 i; i < WALLETS; ++i) {
            uint256 more = uint256(keccak256(abi.encode(seed, i))) % (MAX / 3);
            uint256 before = found ? lists[at].lines[i].total : 0;
            list.lines.push(Line(wallet(i), seed % 7 == 0 ? more + 1 : before + more + 1));
        }
        list.root = treeOf(pay, list.lines)[0];
        list.total = seed % 11 == 0 ? sum(list.lines) / 2 : sum(list.lines);
        list.from = block.timestamp + WAIT;
        address as_ = who(by);
        uint256 most = (block.timestamp - T0) / 1 weeks * MAX;
        bool must = as_ == poster && !earlier && list.total <= most && (!found || list.total >= lists[at].total);
        if (!must) list.cancelled = true; // never became a list
        act(as_, abi.encodeCall(pay.postRoot, (list.root, list.total)), must, "post");
    }

    function cancel(uint256 by) external {
        address as_ = who(by);
        (bool waits, uint256 last) = waiting();
        bool must = as_ != STRANGER && waits;
        if (must) lists[last].cancelled = true;
        act(as_, abi.encodeCall(pay.cancelWaiting, ()), must, "cancel");
    }

    /// A line from any list ever made, also refused, cancelled and old ones.
    function claim(uint256 listSeed, uint256 lineSeed) public {
        if (lists.length == 0) return;
        (bool found, uint256 at) = counting();
        Posted storage list = listSeed % 3 == 0 && found ? lists[at] : lists[listSeed % lists.length];
        Line memory line = list.lines[lineSeed % WALLETS];
        uint256 due = line.total > got[line.account] ? line.total - got[line.account] : 0;
        bool must = !paused && found && list.root == lists[at].root && due > 0 && paid + due <= lists[at].total
            && due <= token.balanceOf(address(pay));
        bytes32[] memory proof = proofOf(treeOf(pay, list.lines), pay.leafOf(line.account, line.total));
        act(STRANGER, abi.encodeCall(pay.claim, (line.account, line.total, proof)), must, "claim");
        if (!must) return;
        got[line.account] = line.total;
        paid += due;
    }

    function claimNow(uint256 lineSeed) external {
        claim(0, lineSeed);
    }

    /// What a normal week looks like, so that random runs also get far.
    function normalWeek(uint256 seed) external {
        vm.warp(block.timestamp + 1 weeks);
        setPause(false, 0);
        post(seed, 1);
        vm.warp(block.timestamp + WAIT);
        claim(0, seed);
        claim(0, seed / 7);
    }

    function setPause(bool on, uint256 by) public {
        address as_ = who(by);
        bool must = as_ == OWNER || (on && as_ == GUARDIAN);
        act(as_, on ? abi.encodeCall(pay.pause, ()) : abi.encodeCall(pay.unpause, ()), must, on ? "pause" : "unpause");
        if (must) paused = on;
    }

    function newPoster(uint256 seed, uint256 by) external {
        address as_ = who(by);
        // forge-lint: disable-next-line(unsafe-typecast)
        address next_ = address(uint160(0xBB00 + seed % 3));
        bool must = as_ == OWNER;
        (bool waits, uint256 last) = waiting();
        if (must && waits) lists[last].cancelled = true;
        act(as_, abi.encodeCall(pay.setPoster, (next_)), must, "newPoster");
        if (must) poster = next_;
    }

    function recovery(uint256 step, uint256 amount, uint256 by) external {
        address as_ = who(by);
        bool must = as_ == OWNER;
        if (step % 4 == 0) {
            amount %= 500 ether;
            act(as_, abi.encodeCall(pay.announceRecovery, (amount)), must, "announce");
            if (must) (recoverAmount, recoverFrom) = (amount, block.timestamp + 14 days);
        } else if (step % 4 == 1 && step % 3 == 0) {
            act(as_, abi.encodeCall(pay.cancelRecovery, ()), must, "cancelRecovery");
            if (must) recoverFrom = 0;
        } else {
            must =
                must && recoverFrom != 0 && block.timestamp >= recoverFrom && block.timestamp <= recoverFrom + 14 days;
            uint256 held = token.balanceOf(address(pay));
            act(as_, abi.encodeCall(pay.recover, ()), must, "recover");
            if (!must) return;
            recovered += recoverAmount < held ? recoverAmount : held;
            recoverFrom = 0;
        }
    }

    // ------------------------------------------------- what must always be true

    function check() external view {
        (bool found, uint256 at) = counting();
        (bytes32 root, uint256 total) = pay.currentList();
        yes(root == (found ? lists[at].root : bytes32(0)), "the right list counts");
        yes(total == (found ? lists[at].total : 0), "with its total");
        yes(total <= pay.ceiling(), "never above the calendar");
        yes(pay.claimedTotal() <= total, "never more paid than listed");
        (bytes32 next_,, uint256 from) = pay.waitingList();
        (bool waits, uint256 last) = waiting();
        yes(next_ == (waits ? lists[last].root : bytes32(0)), "a waiting list is known");
        yes(from == (waits ? lists[last].from : 0), "with its date");
        uint256 all;
        for (uint256 i; i < WALLETS; ++i) {
            address a = wallet(i);
            yes(pay.claimed(a) == got[a] && token.balanceOf(a) == got[a], "each wallet has what it claimed");
            all += got[a];
        }
        yes(all == paid && paid == pay.claimedTotal(), "the sum is right");
        yes(token.balanceOf(address(pay)) + paid + recovered == funded, "no token is missing");
        yes(token.balanceOf(STRANGER) + token.balanceOf(poster) + token.balanceOf(GUARDIAN) == 0, "no key was paid");
    }
}

contract ModelTest {
    Everyone private all;

    function setUp() public {
        all = new Everyone();
        all.setUp();
    }

    function targetContracts() public view returns (address[] memory list) {
        list = new address[](1);
        list[0] = address(all);
    }

    struct FuzzSelector {
        address addr;
        bytes4[] selectors;
    }

    /// Time and claims come up more often than the rest.
    function targetSelectors() public view returns (FuzzSelector[] memory list) {
        bytes4[] memory s = new bytes4[](12);
        s[0] = all.letTimePass.selector;
        s[1] = all.post.selector;
        s[2] = all.cancel.selector;
        s[3] = all.claim.selector;
        s[4] = all.claimNow.selector;
        s[5] = all.setPause.selector;
        s[6] = all.newPoster.selector;
        s[7] = all.recovery.selector;
        s[8] = all.letTimePass.selector;
        s[9] = all.claimNow.selector;
        s[10] = all.normalWeek.selector;
        s[11] = all.normalWeek.selector;
        list = new FuzzSelector[](1);
        list[0] = FuzzSelector(address(all), s);
    }

    function invariant_theContractAgreesWithThePlainBooks() public view {
        all.check();
    }
}
