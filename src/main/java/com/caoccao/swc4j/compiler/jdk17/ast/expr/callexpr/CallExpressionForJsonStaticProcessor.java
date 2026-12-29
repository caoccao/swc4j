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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.ExpressionProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processes call expressions for JSON static methods (JSON.stringify, JSON.parse).
 */
public final class CallExpressionForJsonStaticProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    private static final String JSON_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/JsonApiUtils";

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public CallExpressionForJsonStaticProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private void checkArguments(Swc4jAstCallExpr callExpr, String methodName) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstExprOrSpread arg : callExpr.getArgs()) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        getSourceCode(), arg, "Spread arguments not supported for " + methodName);
            }
        }
    }

    /**
     * Evaluate the arguments that the method does not use.
     */
    private void discardArguments(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstCallExpr callExpr, int startIndex)
            throws Swc4jByteCodeCompilerException {
        for (int i = startIndex; i < callExpr.getArgs().size(); i++) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, callExpr.getArgs().get(i).getExpr());
        }
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (!(callExpr.getCallee() instanceof Swc4jAstMemberExpr memberExpr)) {
            return;
        }
        String methodName = null;
        if (memberExpr.getProp() instanceof Swc4jAstIdentName propIdent) {
            methodName = propIdent.getSym();
        }
        if (methodName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "JSON method name not supported");
        }
        switch (methodName) {
            case ConstantJavaMethod.METHOD_STRINGIFY -> generateStringify(code, classWriter, callExpr);
            case ConstantJavaMethod.METHOD_PARSE -> generateParse(code, classWriter, callExpr);
            default ->
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "JSON." + methodName + "() not supported");
        }
    }

    private void generateParse(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        checkArguments(callExpr, "JSON.parse");
        if (callExpr.getArgs().isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "JSON.parse() requires at least one argument");
        }
        ISwc4jAstExpr expr = callExpr.getArgs().get(0).getExpr();
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
        if (!ConstantJavaType.LJAVA_LANG_STRING.equals(type)) {
            StringApiUtils.convertToString(code, classWriter, type);
        }
        discardArguments(code, classWriter, callExpr, 1);
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                JSON_API_UTILS,
                ConstantJavaMethod.METHOD_PARSE,
                ConstantJavaDescriptor.LJAVA_LANG_STRING__LJAVA_LANG_OBJECT));
    }

    private void generateStringify(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        checkArguments(callExpr, "JSON.stringify");
        var cp = classWriter.getConstantPool();
        List<Swc4jAstExprOrSpread> args = callExpr.getArgs();
        if (args.isEmpty()) {
            code.ldc(cp.addString("undefined"));
            return;
        }
        ExpressionProcessor expressionProcessor = compiler.getExpressionProcessor();
        String objectType = ConstantJavaType.LJAVA_LANG_OBJECT;
        expressionProcessor.generateValue(code, classWriter, args.get(0).getExpr(), objectType);
        String descriptor = ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_STRING;
        if (args.size() > 1) {
            descriptor = ConstantJavaDescriptor.LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT__LJAVA_LANG_STRING;
            // The second argument is a function or a list of keys
            ISwc4jAstExpr replacerExpr = args.get(1).getExpr();
            Argument replacer = CallUtils.inferArgument(compiler, replacerExpr);
            boolean isFunction = Argument.TYPE_FUNCTION.equals(replacer.type())
                    || compiler.getMemory().getScopedFunctionalInterfaceRegistry().getReturnType(replacer.type()) != null;
            expressionProcessor.generateValue(code, classWriter, replacerExpr,
                    isFunction ? ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION : objectType);
            if (args.size() > 2) {
                expressionProcessor.generateValue(code, classWriter, args.get(2).getExpr(), objectType);
            } else {
                code.aconst_null();
            }
            discardArguments(code, classWriter, callExpr, 3);
        }
        code.invokestatic(cp.addMethodRef(
                JSON_API_UTILS,
                ConstantJavaMethod.METHOD_STRINGIFY, descriptor));
    }
}
