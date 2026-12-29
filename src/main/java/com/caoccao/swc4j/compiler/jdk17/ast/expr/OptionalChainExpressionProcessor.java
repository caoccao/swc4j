/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsNonNullExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstOptCall;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for optional chaining expressions.
 * <p>
 * Handles optional member access (a?.b) and optional calls (a?.()).
 * Implements short-circuit evaluation where if any optional link is null,
 * the entire chain evaluates to null.
 * <p>
 * Example: {@code a?.b?.c} compiles to:
 * <pre>
 * 1. Evaluate 'a'
 * 2. If null, return null (short-circuit)
 * 3. Access 'b'
 * 4. If null, return null (short-circuit)
 * 5. Access 'c'
 * </pre>
 */
public final class OptionalChainExpressionProcessor extends BaseAstProcessor<Swc4jAstOptChainExpr> {
    /**
     * Constructs a new OptionalChainExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public OptionalChainExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static void addNullBranch(CodeBuilder code, List<Integer> nullBranches) {
        code.dup();
        nullBranches.add(code.getCurrentOffset());
        code.ifnull(0);
    }

    /**
     * Get the member that a call calls, which can be in an optional chain of its own.
     */
    private static Swc4jAstMemberExpr getMember(ISwc4jAstExpr callee) {
        if (callee instanceof Swc4jAstOptChainExpr optChainExpr) {
            return optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr ? memberExpr : null;
        }
        return callee instanceof Swc4jAstMemberExpr memberExpr ? memberExpr : null;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        int depth = code.getStackDepth();
        List<Integer> nullBranches = new ArrayList<>();
        String type = generateChain(code, classWriter, optChainExpr, nullBranches);
        if (code.getStackDepth() == depth) {
            code.aconst_null(); // The call returns nothing
        } else if (TypeConversionUtils.isPrimitiveType(type)) {
            TypeConversionUtils.boxPrimitiveType(code, classWriter, type, TypeConversionUtils.getWrapperType(type));
        }
        if (!nullBranches.isEmpty()) {
            List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
            CodeGeneratorUtils.patchBranches(code, nullBranches);
            // The receiver is null, so the chain is null as well, whatever its type is
            code.pop();
            code.aconst_null();
            CodeGeneratorUtils.patchBranches(code, endBranches);
        }
    }

    private String generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            Swc4jAstOptCall optCall,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        CallExpressionProcessor callProcessor = compiler.getCallExpressionProcessor();
        List<Swc4jAstExprOrSpread> args = optCall.getArgs();
        ISwc4jAstExpr callee = AstUtils.stripParentheses(optCall.getCallee());
        String type = inferCallType(optChainExpr, optCall);
        Swc4jAstMemberExpr memberExpr = getMember(callee);
        boolean isMethod = memberExpr != null && !isFunctionField(memberExpr);
        if (isMethod && ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null) {
            callProcessor.generateCall(code, classWriter, optChainExpr, memberExpr, args);
        } else if (isMethod) {
            generateReceiver(code, classWriter, memberExpr.getObj(), nullBranches);
            if (optChainExpr.isOptional() || callee instanceof Swc4jAstOptChainExpr calleeChain && calleeChain.isOptional()) {
                addNullBranch(code, nullBranches);
            }
            callProcessor.getMemberProcessor().generate(code, classWriter, optChainExpr, memberExpr, args, true);
        } else {
            String functionType = compiler.getTypeResolver().inferTypeFromExpr(callee);
            if (callProcessor.getFunctionalInterfaceProcessor().getReturnType(functionType) == null) {
                callProcessor.generateCall(code, classWriter, optChainExpr, callee, args); // A standalone function
                return type;
            }
            generateReceiver(code, classWriter, callee, nullBranches);
            if (optChainExpr.isOptional()) {
                addNullBranch(code, nullBranches);
            }
            callProcessor.getFunctionalInterfaceProcessor().generateCall(
                    code, classWriter, optChainExpr, functionType, args);
        }
        return type;
    }

    /**
     * Generate a chain or a part of it. The branches for null leave the null receiver on the stack.
     *
     * @return the type of the value on the stack
     */
    private String generateChain(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        if (optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr) {
            return generateMember(code, classWriter, optChainExpr, memberExpr, nullBranches);
        }
        if (optChainExpr.getBase() instanceof Swc4jAstOptCall optCall) {
            return generateCall(code, classWriter, optChainExpr, optCall, nullBranches);
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), optChainExpr,
                "Unsupported optional chain base type: " + optChainExpr.getBase().getClass().getSimpleName());
    }

    private String generateMember(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            Swc4jAstMemberExpr memberExpr,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, memberExpr);
        if (location == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), memberExpr, "Cannot resolve member '"
                    + memberExpr.getProp() + "' on type " + compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj()));
        }
        if (location.getPrefixSize() == 0) {
            location.generateValue(code, classWriter); // A static field has no receiver
            return location.getType();
        }
        generateReceiver(code, classWriter, memberExpr.getObj(), nullBranches);
        if (optChainExpr.isOptional()) {
            addNullBranch(code, nullBranches);
        }
        location.generateKey(code, classWriter);
        location.generateLoad(code, classWriter);
        return location.getType();
    }

    private void generateReceiver(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr receiver,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerReceiver = receiver;
        while (innerReceiver instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            // A non-null assertion does not end the chain, but parentheses do
            innerReceiver = tsNonNullExpr.getExpr();
        }
        if (innerReceiver instanceof Swc4jAstOptChainExpr nestedChain) {
            String type = generateChain(code, classWriter, nestedChain, nullBranches);
            if (TypeConversionUtils.isPrimitiveType(type)) {
                TypeConversionUtils.boxPrimitiveType(code, classWriter, type, TypeConversionUtils.getWrapperType(type));
            }
        } else {
            compiler.getExpressionProcessor().generateValue(code, classWriter, receiver, null);
        }
    }

    private String inferCallType(Swc4jAstOptChainExpr optChainExpr, Swc4jAstOptCall optCall)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = AstUtils.stripParentheses(optCall.getCallee());
        Swc4jAstMemberExpr memberExpr = getMember(callee);
        return compiler.getCallExpressionProcessor().inferType(
                optChainExpr, memberExpr == null ? callee : memberExpr, optCall.getArgs());
    }

    /**
     * Infer the type of an optional chain together with the types of its elements.
     *
     * @param optChainExpr the optional chain
     * @return the types
     * @throws Swc4jByteCodeCompilerException if the type cannot be determined
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstOptChainExpr optChainExpr)
            throws Swc4jByteCodeCompilerException {
        String type;
        GenericTypeInfo genericTypeInfo = null;
        if (optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr) {
            ValueLocation location = ValueLocation.of(compiler, memberExpr);
            type = location == null ? ConstantJavaType.LJAVA_LANG_OBJECT : location.getType();
            genericTypeInfo = location == null ? null : location.getGenericTypeInfo();
        } else {
            Swc4jAstOptCall optCall = (Swc4jAstOptCall) optChainExpr.getBase();
            Swc4jAstMemberExpr memberExpr = getMember(AstUtils.stripParentheses(optCall.getCallee()));
            if (memberExpr == null) {
                type = inferCallType(optChainExpr, optCall);
            } else {
                GenericTypeInfo.ElementType elementType = compiler.getCallExpressionProcessor().getMemberProcessor()
                        .inferElementType(optChainExpr, memberExpr, optCall.getArgs());
                type = elementType.type();
                genericTypeInfo = elementType.genericTypeInfo();
            }
        }
        return new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_VOID.equals(type)
                ? ConstantJavaType.LJAVA_LANG_OBJECT : TypeConversionUtils.getWrapperType(type), genericTypeInfo);
    }

    /**
     * Infer the type of an optional chain, which can always be null.
     *
     * @param optChainExpr the optional chain
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if the type cannot be determined
     */
    public String inferType(Swc4jAstOptChainExpr optChainExpr) throws Swc4jByteCodeCompilerException {
        return inferElementType(optChainExpr).type();
    }

    private boolean isFunctionField(Swc4jAstMemberExpr memberExpr) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, memberExpr);
        return location != null && compiler.getCallExpressionProcessor().getFunctionalInterfaceProcessor()
                .getReturnType(location.getType()) != null;
    }
}
